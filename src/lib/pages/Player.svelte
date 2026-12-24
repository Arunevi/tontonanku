<script lang="ts">
  import {
    ArrowLeft,
    Captions,
    Check,
    ChevronDown,
    ChevronUp,
    ListVideo,
    List,
    Send,
    Users,
    Download,
    Heart,
    Info,
    LoaderCircle,
    Maximize,
    Maximize2,
    Minimize,
    Music,
    PanelLeftClose,
    Repeat,
    Repeat1,
    ChevronLeft,
    ChevronRight,
    Gauge,
    Link,
    Pause,
    PictureInPicture2,
    Play,
    RotateCcw,
    RotateCw,
    Settings2,
    SkipForward,
    Volume2,
    VolumeX,
    X,
  } from "@lucide/svelte";
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { api, CONVERT_EXTENSIONS, isAndroid } from "../api";
  import { androidPlayer, listenPlayerActions, videoRect, type PlayerAction } from "../android.svelte";
  import { DOUBLE_TAP_MS, SEEK_STEP, TapTracker } from "../taps";
  import { formatDuration, qualityLabel, qualityRank, subtitleLabel } from "../format";
  import { store } from "../store.svelte";
  import type { Marks, Quality, Subtitle, SubtitleOption, Video, VideoFile } from "../types";
  import { buildSkips, chapterAt, skipAt, type Skip } from "../marks";
  import { videoMenu } from "../menus";
  import { copyText } from "../clipboard";
  import { claimVideo, ownsVideo, parkVideo, releaseVideo, videoInPip, type MediaOwner } from "../media";

  // Komponen ini di-mount ulang setiap video berganti (lihat {#key} di App.svelte),
  // tapi TIDAK di-unmount saat pengguna kembali ke galeri: pemutar hanya diperkecil
  // ke menu kiri supaya video/musik tetap berputar dan hanya ada satu elemen <video>.
  const session = store.player!;
  const video = session.video;
  const queue = session.queue;
  let library = $state<Video[]>([]);
  /** Antrean dari galeri; bila hanya berisi video ini, pakai semua video terbaru. */
  const watchList = $derived(queue.length > 1 ? queue : library);
  /** Video berikutnya; dengan "ulangi semua", setelah yang terakhir kembali ke yang pertama. */
  const nextVideo = $derived.by(() => {
    // Antrean buatan pengguna didahulukan.
    const queued = store.upNext.find((v) => v.id !== video.id);
    if (queued) return queued;
    const i = watchList.findIndex((v) => v.id === video.id);
    if (i >= 0 && i < watchList.length - 1) return watchList[i + 1];
    if (store.repeatAll && watchList.length > 1) return watchList[0];
    return null;
  });
  const autoplay = $derived(store.settings?.autoplayNext ?? true);

  const mode = $derived(store.player?.mode ?? "watch");
  /** Android: seluruh aplikasi sedang jadi jendela PiP kecil, jadi hanya videonya yang tampil. */
  const nativePip = $derived(androidPlayer.pip);
  /** Diperkecil ke menu kiri: kontrol ringkas, keyboard untuk halaman lain. */
  const docked = $derived(mode === "dock" && !nativePip);
  const compact = $derived(docked);
  /** Di HP pemutar kecil berupa bilah selebar layar di atas navbar bawah. */
  const bar = $derived(docked && store.narrow);
  /** Halaman tonton seperti YouTube. */
  const watch = $derived(mode === "watch" && !nativePip);

  let el = $state<HTMLVideoElement>();
  let paused = $state(true);
  let current = $state(0);
  let duration = $state(video.duration);
  let buffered = $state(0);
  let volume = $state(Number(localStorage.getItem("ttk.volume") ?? 1));
  let muted = $state(false);
  let fullscreen = $state(false);
  let controlsVisible = $state(true);
  let subtitleLang = $state<string | null>(localStorage.getItem("ttk.subs") || null);
  /** Menu kontrol yang terbuka: Pengaturan (dengan halaman di dalamnya), Subtitle, atau Putar ulang. */
  let menu = $state<"settings" | "subs" | "repeat" | null>(null);
  let settingsPage = $state<"main" | "quality" | "speed" | "subs" | "chapters">("main");
  /** Klik pada video yang hanya menutup menu tidak ikut memutar/menjeda. */
  let swallowClick = false;
  let menuBox = $state<HTMLElement>();
  /** Lebar bilah kontrol: tombol yang tidak muat dipindah ke menu Pengaturan. */
  let barWidth = $state(1000);
  let surfaceHeight = $state(400);
  const tight = $derived(barWidth < 560);
  const showSeek = $derived(barWidth >= 430);
  const showCC = $derived(barWidth >= 600);
  const showPip = $derived(barWidth >= 660);
  /** Di halaman tonton tombol "Perkecil ke menu" sudah ada di atas video. */
  const showMinBtn = $derived(mode === "full" && barWidth >= 720);
  const roomy = $derived(barWidth >= 820);
  const showQualityText = $derived(barWidth >= 900);
  const RATES = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];
  let rate = $state(Number(sessionStorage.getItem("ttk.rate")) || 1);
  const rateLabel = (r: number) => (r === 1 ? "Normal" : `${String(r).replace(".", ",")}x`);
  /** `side`: tampil di sisi yang diketuk (HP), bukan di tengah. */
  let flash = $state<{ icon: "play" | "pause" | "fwd" | "back" | "vol"; text?: string; side?: -1 | 1 } | null>(null);
  /** Video panjang dilanjutkan otomatis; tawarkan "mulai dari awal". */
  let resumeNotice = $state<number | null>(null);
  /** Video pendek (di bawah 10 menit) diputar dari awal; tawarkan "lanjutkan". */
  let resumeOffer = $state<number | null>(null);
  let countdown = $state<number | null>(null);
  let loadError = $state<string | null>(null);
  /** Berkas yang gagal diputar bisa diubah ke MP4 (MKV, AVI, …). */
  let convertable = $state(false);
  let converting = $state<{ percent: number; stage: string } | null>(null);
  let inPip = $state(false);

  function fallbackFile(): VideoFile {
    return {
      label: video.audioOnly ? "audio" : video.height ? `${video.height}p` : "best",
      width: video.width,
      height: video.height,
      filePath: video.filePath,
      filesize: video.filesize,
      vcodec: null,
      acodec: null,
      fps: null,
      createdAt: video.downloadedAt,
    };
  }

  // Berkas & subtitle bisa bertambah selama pemutar terbuka (unduhan resolusi/subtitle baru).
  let files = $state<VideoFile[]>(video.files?.length ? video.files : [fallbackFile()]);
  let subtitles = $state<Subtitle[]>(video.subtitles);
  let heights = $state<number[]>(video.availableHeights ?? []);
  let subOptions = $state<SubtitleOption[] | null>(null);
  let fetchingSub = $state<string | null>(null);

  const preferred = localStorage.getItem("ttk.quality");
  let currentFile = $state<VideoFile>(
    untrack(
      () =>
        files.find((f) => f.label === preferred && f.label !== "audio") ??
        files.find((f) => f.filePath === video.filePath) ??
        files[0],
    ),
  );
  /** Posisi & status yang dipulihkan setelah berganti resolusi. */
  let pendingSwitch: { time: number; play: boolean } | null = null;

  const src = $derived(api.fileSrc(currentFile.filePath));
  const audioOnly = $derived(currentFile.label === "audio" || (video.audioOnly && files.length === 1));
  const poster = api.fileSrc(video.thumbnailPath);
  const tracks = $derived(subtitles.map((s) => ({ ...s, src: api.fileSrc(s.path) })).filter((t) => t.src));

  const jobs = $derived(
    store.downloads.filter(
      (j) => j.videoId === video.id && (j.status === "queued" || j.status === "running" || j.status === "processing"),
    ),
  );
  const activeSubLabel = $derived(subtitleLang && tracks.some((t) => t.lang === subtitleLang) ? subtitleLabel(subtitleLang) : "Mati");
  /** Lencana kecil di tombol Pengaturan saat label kualitas tidak muat. */
  const qualityBadge = $derived.by(() => {
    const h = currentFile.height ?? 0;
    return h >= 2160 ? "4K" : h >= 1440 ? "2K" : h >= 720 ? "HD" : "";
  });
  const subJob = $derived(store.subtitleJobs.find((j) => j.videoId === video.id) ?? null);

  /** Baris menu resolusi: yang sudah diunduh dan yang masih bisa diunduh. */
  const qualityRows = $derived.by(() => {
    const rows: { label: string; file: VideoFile | null }[] = files.map((f) => ({ label: f.label, file: f }));
    for (const h of heights) {
      const label = `${h}p`;
      if (!rows.some((r) => r.label === label)) rows.push({ label, file: null });
    }
    if (!rows.some((r) => r.label === "audio")) rows.push({ label: "audio", file: null });
    return rows.sort((a, b) => qualityRank(b.label) - qualityRank(a.label));
  });
  const missingSubs = $derived.by(() => {
    const have = new Set(subtitles.map((s) => s.lang));
    const opts = subOptions ?? [];
    const list: SubtitleOption[] = opts.length
      ? opts
      : [
          { lang: "id", name: "Indonesia", auto: true },
          { lang: "en", name: "Inggris", auto: true },
        ];
    return list.filter((o) => !have.has(o.lang));
  });

  // ---------- Bab dan bagian sponsor ----------

  let marks = $state<Marks | null>(null);
  const chapters = $derived((marks?.chapters ?? []).filter((c) => c.start < duration));
  const chapter = $derived(chapterAt(chapters, current));
  // Anggota nonton bareng mengikuti posisi tuan rumah, jadi tidak melompat sendiri.
  const skips = $derived(
    store.party?.role === "member" ? [] : buildSkips(marks?.segments ?? [], store.settings?.skipSegments ?? [], duration),
  );
  /** Bagian yang ingin ditonton pengguna: dibatalkan lompatannya, atau sengaja dibuka lewat bilah waktu. */
  let keepSkips = new Set<number>();
  let skipNotice = $state<Skip | null>(null);
  let skipTimer: ReturnType<typeof setTimeout> | undefined;

  function autoSkip(time: number) {
    if (!el || el.paused || el.seeking || pendingSwitch || firstLoad) return;
    const s = skipAt(skips, time);
    if (!s || keepSkips.has(s.start)) return;
    el.currentTime = s.end;
    skipNotice = s;
    clearTimeout(skipTimer);
    skipTimer = setTimeout(() => (skipNotice = null), 5000);
  }

  function undoSkip(s: Skip) {
    keepSkips.add(s.start);
    skipNotice = null;
    if (el) el.currentTime = s.start;
  }

  /** Pindah ke posisi pilihan pengguna. Bila jatuh di dalam bagian sponsor, bagian itu diputar. */
  function seekTo(time: number) {
    const s = skipAt(skips, time);
    if (s) keepSkips.add(s.start);
    if (el) el.currentTime = time;
  }

  let hideTimer: ReturnType<typeof setTimeout> | undefined;
  let saveTimer: ReturnType<typeof setInterval> | undefined;
  let countdownTimer: ReturnType<typeof setInterval> | undefined;
  let flashTimer: ReturnType<typeof setTimeout> | undefined;
  let lastSaved = video.lastPosition;
  let firstLoad = true;

  /** True setelah pemutar ditutup: media sudah dikosongkan, jadi posisinya (0) tidak boleh disimpan. */
  let stopped = false;

  function savePosition(pos = el?.currentTime ?? 0) {
    // Saat ditutup atau berganti resolusi, elemen <video> sempat kembali ke 0 dan
    // memicu event "pause"; jangan sampai itu menimpa posisi tontonan.
    // Sebelum video ini selesai dimuat, elemen bersama masih bisa melaporkan posisi video sebelumnya.
    if (stopped || pendingSwitch || firstLoad) return;
    if (Math.abs(pos - lastSaved) < 1) return;
    lastSaved = pos;
    video.lastPosition = pos;
    api.savePosition(video.id, pos).catch(() => {});
  }

  /** Batas video pendek: 10 menit. */
  const SHORT_VIDEO = 600;

  function onLoaded() {
    if (!el) return;
    loadError = null;
    convertable = false;
    duration = el.duration || video.duration;
    el.volume = volume;
    el.muted = muted;
    if (pendingSwitch) {
      el.currentTime = Math.min(pendingSwitch.time, duration);
      if (pendingSwitch.play) el.play().catch(() => {});
      pendingSwitch = null;
    } else if (firstLoad) {
      const pos = video.lastPosition;
      if (pos > 5 && pos < duration - 10) {
        // Di bawah 10 menit diputar ulang dari awal, kecuali tombol "Lanjutkan" yang ditekan.
        if (duration < SHORT_VIDEO && !session.resume) {
          resumeOffer = pos;
          setTimeout(() => (resumeOffer = null), 8000);
        } else {
          el.currentTime = pos;
          resumeNotice = pos;
          setTimeout(() => (resumeNotice = null), 8000);
        }
      }
      el.play().catch(() => {});
    }
    firstLoad = false;
    applySubtitles();
  }

  function applySubtitles() {
    if (!el) return;
    for (const t of Array.from(el.textTracks)) {
      t.mode = t.language === subtitleLang ? "showing" : "hidden";
    }
  }

  async function setSubtitle(lang: string | null) {
    subtitleLang = lang;
    localStorage.setItem("ttk.subs", lang ?? "");
    await tick();
    applySubtitles();
    menu = null;
  }

  async function loadSubOptions() {
    if (subOptions == null) subOptions = await api.subtitleOptions(video.id).catch(() => []);
  }

  function openSubsMenu() {
    menu = menu === "subs" ? null : "subs";
    if (menu === "subs") loadSubOptions();
  }

  function openSettings() {
    settingsPage = "main";
    menu = menu === "settings" ? null : "settings";
  }

  function openSettingsPage(page: typeof settingsPage) {
    settingsPage = page;
    if (page === "subs") loadSubOptions();
  }

  function setRate(r: number) {
    rate = r;
    sessionStorage.setItem("ttk.rate", String(r));
    if (fastHold) rateBeforeHold = r;
    else if (el) {
      el.defaultPlaybackRate = r;
      el.playbackRate = r;
    }
    menu = null;
  }

  /**
   * Klik di luar menu menutupnya. Bila klik itu di atas video, video tidak ikut diputar/dijeda
   * (seperti YouTube); tombol lain tetap bekerja seperti biasa.
   */
  function onWindowPointerDown(e: PointerEvent) {
    swallowClick = false;
    if (!menu) return;
    const t = e.target as HTMLElement | null;
    if (!t || menuBox?.contains(t) || t.closest("[data-menu-toggle]")) return;
    menu = null;
    if (el && (t === el || el.contains(t))) swallowClick = true;
  }

  // ---------- Ketukan jari (HP) ----------

  const taps = new TapTracker();
  let tapTimer: ReturnType<typeof setTimeout> | undefined;

  /**
   * Ketuk dua kali di kanan/kiri = maju/mundur 10 detik, di tengah = layar penuh. Putar/jeda
   * menunggu sebentar supaya ketukan pertama dari ketuk dua kali tidak ikut menjeda video.
   * Didengarkan di seluruh area video, karena bilah kontrol menutupi sebagian besar video di HP.
   */
  function onSurfaceClick(e: MouseEvent) {
    if (compact || nativePip || (e as PointerEvent).pointerType !== "touch") return;
    const t = e.target as HTMLElement;
    if (t.closest("button, a, input, [role='slider'], [role='menu']")) return taps.reset();
    if (swallowClick || performance.now() - store.menuClosed.at < 500) {
      swallowClick = false;
      return;
    }
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const res = taps.tap((e.clientX - box.left) / box.width, performance.now());
    clearTimeout(tapTimer);
    if (res.kind === "seek") {
      seekBy(res.side * SEEK_STEP);
      showFlash({ icon: res.side > 0 ? "fwd" : "back", text: `${res.total} dtk`, side: res.side });
    } else if (res.kind === "center") {
      toggleFullscreen();
    } else if (t === el) {
      tapTimer = setTimeout(toggle, DOUBLE_TAP_MS);
    }
  }

  /** Menu klik kanan di atas video. */
  function videoContextMenu(e: MouseEvent) {
    if (compact) return;
    menu = null;
    store.openContextMenu(e, [
      { label: paused ? "Putar" : "Jeda", icon: paused ? Play : Pause, action: toggle },
      { label: "Ulangi video ini", checked: store.repeatOne, action: () => store.setRepeatOne(!store.repeatOne) },
      { label: "Ulangi semua", checked: store.repeatAll, action: () => store.setRepeatAll(!store.repeatAll) },
      "sep",
      ...(pipSupported && !audioOnly ? [{ label: inPip ? "Keluar dari Picture in Picture" : "Picture in Picture", icon: PictureInPicture2, action: togglePip }] : []),
      { label: mode === "full" ? "Keluar dari layar penuh" : "Layar penuh", icon: mode === "full" ? Minimize : Maximize, action: toggleFullscreen },
      ...(video.remote
        ? []
        : [
            "sep" as const,
            ...(/^https?:\/\//.test(video.sourceUrl)
              ? [
                  {
                    label: "Salin tautan asli",
                    icon: Link,
                    action: async () => store.toast(
                      (await copyText(video.sourceUrl)) ? { tone: "success", title: "Tautan disalin" } : { tone: "error", title: "Tautan gagal disalin" },
                      2500,
                    ),
                  },
                ]
              : []),
            { label: "Detail berkas", icon: Info, action: () => (store.inspecting = video) },
          ]),
    ]);
  }

  async function downloadSub(lang: string) {
    fetchingSub = lang;
    try {
      const subs = await api.downloadSubtitles(video.id, lang);
      subtitles = subs;
      const got = subs.find((s) => s.lang === lang || s.lang.startsWith(`${lang}-`));
      store.toast({ tone: "success", title: "Subtitle terunduh", message: subtitleLabel(got?.lang ?? lang) });
      if (got) await setSubtitle(got.lang);
    } catch (e) {
      store.error(e, "Subtitle belum bisa diunduh");
    } finally {
      fetchingSub = null;
    }
  }

  /** Berkas VP9 (1440p/4K) yang tidak didukung WebView: pindah ke resolusi lain bila ada. */
  function onMediaError() {
    const vp9 = /^vp0?9/i.test(currentFile.vcodec ?? "");
    if (vp9) {
      const fallback = files
        .filter((f) => f.filePath !== currentFile.filePath && f.label !== "audio" && !/^vp0?9/i.test(f.vcodec ?? ""))
        .sort((a, b) => (b.height ?? 0) - (a.height ?? 0))[0];
      if (fallback) {
        store.toast({
          tone: "info",
          title: `${qualityLabel(currentFile.label)} tidak bisa diputar di perangkat ini`,
          message: `Beralih ke ${qualityLabel(fallback.label)}.`,
        });
        switchFile(fallback);
        return;
      }
      loadError = `Perangkat ini belum bisa memutar video ${qualityLabel(currentFile.label)} (VP9). Unduh resolusi 1080p atau lebih rendah dari menu resolusi.`;
      return;
    }
    const ext = currentFile.filePath.split(".").pop()?.toLowerCase() ?? "";
    if (CONVERT_EXTENSIONS.includes(ext)) {
      convertable = true;
      loadError = `Berkas ${ext.toUpperCase()} tidak bisa diputar langsung di aplikasi. Ubah ke MP4 dulu, biasanya hanya butuh beberapa detik sampai beberapa menit.`;
      return;
    }
    loadError = "Berkas video tidak bisa diputar. Mungkin sudah dipindah atau dihapus dari disk.";
  }

  async function convertToMp4() {
    const from = currentFile;
    converting = { percent: 0, stage: "Menyiapkan" };
    const stop = await api.onConvertProgress((p) => {
      if (p.videoId === video.id && !p.done) converting = { percent: p.percent, stage: p.stage };
    });
    try {
      const fresh = await api.convertVideo(video.id, from.filePath);
      const fallback = fresh.files.find((f) => f.label === from.label) ?? fresh.files[0];
      files = fresh.files;
      subtitles = fresh.subtitles;
      convertable = false;
      loadError = null;
      if (fallback) currentFile = fallback;
      store.toast({ tone: "success", title: "Sudah diubah ke MP4", message: "Video siap diputar." });
    } catch (e) {
      store.error(e, "Gagal mengubah ke MP4");
    } finally {
      stop();
      converting = null;
    }
  }

  function switchFile(f: VideoFile) {
    menu = null;
    if (f.filePath === currentFile.filePath) return;
    pendingSwitch = { time: el?.currentTime ?? 0, play: !!el && !el.paused };
    currentFile = f;
    if (f.label !== "audio") localStorage.setItem("ttk.quality", f.label);
  }

  async function downloadQuality(label: string) {
    try {
      const res = await api.addDownloads(
        [{ id: video.id, title: video.title, url: video.sourceUrl, duration: video.duration }],
        [label as Quality],
      );
      store.afterEnqueue(res);
      if (res.added.length) {
        store.toast({ tone: "success", title: `Mengunduh ${qualityLabel(label)}`, message: "Bisa dipilih di sini setelah selesai." });
      } else {
        store.toast({ tone: "info", title: `${qualityLabel(label)} sudah ada atau sedang diunduh` });
      }
    } catch (e) {
      store.error(e, "Gagal menambahkan ke antrean");
    }
  }

  function showFlash(f: typeof flash) {
    flash = f;
    clearTimeout(flashTimer);
    flashTimer = setTimeout(() => (flash = null), 650);
  }

  function toggle() {
    if (!el) return;
    if (el.paused) el.play().catch(() => {});
    else el.pause();
    if (!compact) showFlash({ icon: el.paused ? "pause" : "play" });
  }

  function seekBy(delta: number) {
    if (!el) return;
    el.currentTime = Math.min(Math.max(0, el.currentTime + delta), duration);
    if (!compact) showFlash({ icon: delta > 0 ? "fwd" : "back", text: `${Math.abs(delta)} dtk` });
  }

  function setVolume(v: number) {
    volume = Math.min(1, Math.max(0, v));
    muted = volume === 0;
    if (el) {
      el.volume = volume;
      el.muted = muted;
    }
    localStorage.setItem("ttk.volume", String(volume));
  }

  async function setWindowFullscreen(on: boolean) {
    if (fullscreen === on) return;
    fullscreen = on;
    try {
      await api.setFullscreen(on);
    } catch {
      fullscreen = !on;
    }
  }

  /** Halaman tonton ⇄ layar penuh. */
  function toggleFullscreen() {
    if (!store.player) return;
    store.player.mode = mode === "full" ? "watch" : "full";
  }

  // Layar penuh jendela mengikuti mode: masuk saat mode "full", keluar saat meninggalkannya.
  let prevMode = untrack(() => mode);
  $effect(() => {
    const m = mode;
    untrack(() => {
      if (m === prevMode) return;
      if (m === "full") setWindowFullscreen(true);
      else if (prevMode === "full") setWindowFullscreen(false);
      prevMode = m;
    });
  });

  // ---------- Picture in Picture ----------

  type WebkitVideo = HTMLVideoElement & {
    webkitSupportsPresentationMode?: (mode: string) => boolean;
    webkitSetPresentationMode?: (mode: string) => void;
    webkitPresentationMode?: string;
  };

  const pipSupported = $derived.by(() => {
    if (isAndroid) return androidPlayer.pipAvailable;
    const v = el as WebkitVideo | undefined;
    return !!v && (document.pictureInPictureEnabled || typeof v.webkitSupportsPresentationMode === "function");
  });

  async function togglePip() {
    const v = el as WebkitVideo | undefined;
    if (!v) return;
    try {
      if (isAndroid) {
        await api.enterPip();
      } else if (inPip) {
        if (document.pictureInPictureElement) await document.exitPictureInPicture();
        else v.webkitSetPresentationMode?.("inline");
      } else if (v.requestPictureInPicture && document.pictureInPictureEnabled) {
        await v.requestPictureInPicture();
      } else {
        v.webkitSetPresentationMode?.("picture-in-picture");
      }
    } catch (e) {
      store.error(e, "Picture in Picture tidak bisa dibuka");
    }
  }

  function exitPip() {
    const v = el as WebkitVideo | undefined;
    try {
      if (v && document.pictureInPictureElement === v) document.exitPictureInPicture().catch(() => {});
      if (v?.webkitPresentationMode === "picture-in-picture") v.webkitSetPresentationMode?.("inline");
    } catch {
      /* abaikan */
    }
  }

  /** PiP bawaan Mac/Windows hanya mengeluarkan video dari aplikasi; tampilan aplikasi tidak berubah. */
  function onPipChange(active: boolean) {
    inPip = active;
  }

  // ---------- Navigasi ----------

  /**
   * Dari layar penuh kembali ke halaman tonton. Dari halaman tonton kembali ke galeri:
   * bila sedang berputar, pemutar diperkecil dan tetap jalan.
   */
  function back() {
    savePosition();
    menu = null;
    if (mode === "full") {
      store.expandPlayer();
      return;
    }
    if (el && !el.paused) store.minimizePlayer();
    else close();
  }

  /** Perkecil ke menu kiri bagian bawah; tetap berputar. */
  function minimize() {
    menu = null;
    store.minimizePlayer();
  }

  function close() {
    savePosition();
    if (fullscreen) api.setFullscreen(false).catch(() => {});
    store.stopPlayer();
  }

  function playNext() {
    if (!nextVideo) return;
    // Anggota nonton bareng mengikuti video tuan rumah.
    if (store.party?.role === "member") return;
    clearInterval(countdownTimer);
    savePosition();
    const target = nextVideo;
    store.removeFromQueue(target.id);
    store.player = { video: target, queue: watchList, mode: store.player?.mode ?? "watch" };
  }

  function onEnded() {
    // Tandai selesai supaya tidak "lanjut" dari ujung video.
    lastSaved = -10;
    savePosition(0);
    if (store.repeatOne && el) {
      // Ulangi video ini: putar lagi dari awal.
      el.currentTime = 0;
      el.play().catch(() => {});
      return;
    }
    if (store.repeatAll && watchList.length <= 1 && el) {
      // Ulangi semua dengan satu video: putar lagi dari awal.
      el.currentTime = 0;
      el.play().catch(() => {});
      return;
    }
    if (nextVideo && autoplay) {
      countdown = 5;
      countdownTimer = setInterval(() => {
        countdown = (countdown ?? 1) - 1;
        if (countdown <= 0) playNext();
      }, 1000);
    }
  }

  function cancelCountdown() {
    clearInterval(countdownTimer);
    countdown = null;
  }

  function poke() {
    controlsVisible = true;
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => {
      if (!paused && !menu && !store.menu) controlsVisible = false;
    }, 2600);
  }

  function seekFromBar(e: MouseEvent | PointerEvent) {
    const bar = e.currentTarget as HTMLElement;
    const rect = bar.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    seekTo(ratio * duration);
  }

  let hoverRatio = $state<number | null>(null);

  function onkeydown(e: KeyboardEvent) {
    // Di mode kecil, tombol keyboard dipakai halaman lain (mis. kotak pencarian).
    if (compact || store.inspecting) return;
    const t = e.target as HTMLElement | null;
    if (t && (t.tagName === "TEXTAREA" || t.isContentEditable || (t.tagName === "INPUT" && (t as HTMLInputElement).type !== "range"))) return;
    poke();
    switch (e.key) {
      case " ":
        // Ketuk = putar/jeda. Tahan = kecepatan 2x selama ditahan (seperti YouTube).
        e.preventDefault();
        if (e.repeat || spaceTimer || fastHold) break;
        spaceTimer = setTimeout(() => {
          spaceTimer = undefined;
          if (!el) return;
          // Video sedang dijeda: tahan spasi cukup memutarnya.
          if (el.paused) return toggle();
          fastHold = true;
          rateBeforeHold = el.playbackRate || 1;
          el.playbackRate = 2;
        }, 350);
        break;
      case "k":
        e.preventDefault();
        toggle();
        break;
      case "ArrowRight":
        e.preventDefault();
        seekBy(e.shiftKey ? 30 : 10);
        break;
      case "ArrowLeft":
        e.preventDefault();
        seekBy(e.shiftKey ? -30 : -10);
        break;
      case "ArrowUp":
        e.preventDefault();
        setVolume(volume + 0.1);
        showFlash({ icon: "vol", text: `${Math.round(volume * 100)}%` });
        break;
      case "ArrowDown":
        e.preventDefault();
        setVolume(volume - 0.1);
        showFlash({ icon: "vol", text: `${Math.round(volume * 100)}%` });
        break;
      case "f":
      case "F":
        e.preventDefault();
        toggleFullscreen();
        break;
      case "m":
      case "M":
        setVolume(muted ? volume || 1 : 0);
        break;
      case "c":
      case "C":
        if (tracks.length) setSubtitle(subtitleLang ? null : tracks[0].lang);
        break;
      case "n":
      case "N":
        playNext();
        break;
      case "p":
      case "P":
        if (pipSupported && !audioOnly) togglePip();
        break;
      case "i":
      case "I":
        if (!video.remote) store.inspecting = video;
        break;
      case "Escape":
        if (menu) menu = null;
        else back();
        break;
    }
  }

  let spaceTimer: ReturnType<typeof setTimeout> | undefined;
  /** Spasi sedang ditahan: video berputar 2x. */
  let fastHold = $state(false);
  let rateBeforeHold = 1;

  function endFastHold() {
    clearTimeout(spaceTimer);
    spaceTimer = undefined;
    if (fastHold) {
      fastHold = false;
      if (el) el.playbackRate = rateBeforeHold;
    }
  }

  function onkeyup(e: KeyboardEvent) {
    if (e.key !== " ") return;
    if (spaceTimer) {
      // Dilepas sebelum dianggap ditahan: ketukan biasa.
      clearTimeout(spaceTimer);
      spaceTimer = undefined;
      if (!compact && !store.inspecting) toggle();
      return;
    }
    if (fastHold) {
      e.preventDefault();
      endFastHold();
    }
  }

  // ---------- Kontrol media sistem (tombol media, Now Playing macOS) ----------

  function setupMediaSession() {
    if (!("mediaSession" in navigator)) return;
    try {
      navigator.mediaSession.metadata = new MediaMetadata({
        title: video.title,
        artist: video.channel,
        album: "TontonanKu",
        artwork: poster ? [{ src: poster, sizes: "512x288", type: "image/jpeg" }] : [],
      });
      const set = (action: MediaSessionAction, fn: MediaSessionActionHandler | null) => {
        try {
          navigator.mediaSession.setActionHandler(action, fn);
        } catch {
          /* aksi tidak didukung */
        }
      };
      set("play", () => el?.play().catch(() => {}));
      set("pause", () => el?.pause());
      set("seekbackward", () => seekBy(-10));
      set("seekforward", () => seekBy(10));
      set("nexttrack", nextVideo ? () => playNext() : null);
      set("stop", () => close());
    } catch {
      /* WebView tanpa Media Session */
    }
  }

  function clearMediaSession() {
    if (!("mediaSession" in navigator)) return;
    try {
      navigator.mediaSession.metadata = null;
      for (const a of ["play", "pause", "seekbackward", "seekforward", "nexttrack", "stop"] as MediaSessionAction[]) {
        navigator.mediaSession.setActionHandler(a, null);
      }
    } catch {
      /* abaikan */
    }
  }

  // ---------- Android: layar kunci, notifikasi media, putar di latar, dan PiP ----------

  function onPlayerAction(action: PlayerAction, value: number) {
    switch (action) {
      case "play":
        // Hitung mundur ke video berikutnya dihitung sedang memutar, jadi "putar" langsung melanjutkannya.
        if (countdown != null) playNext();
        else el?.play().catch(() => {});
        break;
      case "pause":
        cancelCountdown();
        el?.pause();
        break;
      case "next":
        playNext();
        break;
      case "back":
        seekBy(-SEEK_STEP);
        break;
      case "forward":
        seekBy(SEEK_STEP);
        break;
      case "seek":
        seekTo(value);
        break;
      case "stop":
        // Dijeda dulu: saat layar mati, animasi penutup (yang mengosongkan media) bisa tertunda.
        el?.pause();
        close();
        break;
    }
  }

  /** Bertambah saat posisi atau letak video berubah tanpa ada keadaan lain yang ikut berubah. */
  let androidTick = $state(0);
  let androidTimer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    if (!isAndroid) return;
    // Semua yang dibaca di sini memicu pengiriman ulang; posisi berjalan sendiri di sisi Android.
    void [androidTick, dockRect, mode, nativePip];
    const playing = !paused || countdown != null;
    const state = {
      active: true,
      playing,
      title: video.title,
      artist: video.channel,
      artwork: video.remote ? null : video.thumbnailPath,
      duration: Number.isFinite(duration) ? duration : 0,
      rate: fastHold ? 2 : rate,
      hasNext: !!nextVideo && store.party?.role !== "member",
      autoPip: playing && !audioOnly && androidPlayer.autoPip,
    };
    clearTimeout(androidTimer);
    // Sebentar ditunda: ganti video memicu jeda, muat, lalu putar secara beruntun.
    androidTimer = setTimeout(() => {
      const v = el;
      if (!v) return;
      api
        .playerState({
          ...state,
          position: v.currentTime || 0,
          width: v.videoWidth,
          height: v.videoHeight,
          rect: nativePip ? null : videoRect(v),
        })
        .then((pip) => (androidPlayer.pipAvailable = pip))
        .catch(() => {});
    }, 120);
  });

  function clearAndroidPlayer() {
    if (!isAndroid) return;
    api
      .playerState({ active: false, playing: false, title: "", artist: "", artwork: null, position: 0, duration: 0, rate: 1, hasNext: false, autoPip: false, width: 0, height: 0, rect: null })
      .catch(() => {});
  }

  $effect(() => {
    const state = paused ? "paused" : "playing";
    if ("mediaSession" in navigator) navigator.mediaSession.playbackState = state;
  });

  // Saat pustaka berubah (unduhan resolusi/subtitle baru selesai), muat ulang daftar berkas.
  let seenVersion = untrack(() => store.libraryVersion);
  $effect(() => {
    const v = store.libraryVersion;
    if (v === seenVersion) return;
    seenVersion = v;
    api
      .getVideo(video.id)
      .then((fresh) => {
        if (fresh.files?.length) files = fresh.files;
        subtitles = fresh.subtitles;
        if (fresh.availableHeights?.length) heights = fresh.availableHeights;
      })
      .catch(() => {});
  });

  // Event PiP belum ada di tipe elemen Svelte, jadi dipasang manual.
  $effect(() => {
    const v = el as WebkitVideo | undefined;
    if (!v) return;
    const enter = () => onPipChange(true);
    const leave = () => onPipChange(false);
    const webkit = () => onPipChange(v.webkitPresentationMode === "picture-in-picture");
    v.addEventListener("enterpictureinpicture", enter);
    v.addEventListener("leavepictureinpicture", leave);
    v.addEventListener("webkitpresentationmodechanged", webkit);
    return () => {
      v.removeEventListener("enterpictureinpicture", enter);
      v.removeEventListener("leavepictureinpicture", leave);
      v.removeEventListener("webkitpresentationmodechanged", webkit);
    };
  });

  // Mode kecil: tutup menu; kembali ke halaman tonton/layar penuh: tampilkan kontrol lagi.
  $effect(() => {
    if (compact) untrack(() => (menu = null));
    else untrack(poke);
  });

  // ---------- Elemen video bersama ----------

  let offVideo: (() => void)[] = [];

  /** Lepas semua event dari elemen bersama; pemutar ini tidak lagi mengendalikannya. */
  function detachVideo() {
    offVideo.forEach((off) => off());
    offVideo = [];
    el = undefined;
  }

  const me: MediaOwner = {
    // Video lain mengambil alih (mis. video berikutnya): simpan posisi lalu lepas.
    release() {
      savePosition();
      stopped = true;
      detachVideo();
    },
  };

  function attachVideo(host: HTMLDivElement) {
    const v = claimVideo(me);
    v.className = "size-full object-contain";
    host.appendChild(v);
    const on = <K extends keyof HTMLMediaElementEventMap>(type: K, fn: (e: HTMLMediaElementEventMap[K]) => void) => {
      v.addEventListener(type, fn);
      offVideo.push(() => v.removeEventListener(type, fn));
    };
    on("play", () => (paused = false));
    on("pause", () => {
      paused = true;
      savePosition();
      controlsVisible = true;
    });
    on("timeupdate", () => {
      current = v.currentTime;
      autoSkip(current);
    });
    on("seeked", () => {
      current = v.currentTime;
      androidTick++;
    });
    on("loadedmetadata", () => {
      onLoaded();
      androidTick++;
    });
    on("progress", () => {
      if (v.buffered.length && duration) buffered = (v.buffered.end(v.buffered.length - 1) / duration) * 100;
    });
    on("ended", onEnded);
    on("error", onMediaError);
    const byTouch = (e: MouseEvent) => (e as PointerEvent).pointerType === "touch";
    let touchedAt = -Infinity;
    const click = (e: MouseEvent) => {
      if (compact) return store.expandPlayer();
      // Ketukan jari diurus onSurfaceClick.
      if (byTouch(e)) {
        touchedAt = performance.now();
        return;
      }
      // Klik ini hanya menutup menu (menu kontrol atau menu klik kanan): jangan putar/jeda.
      if (swallowClick || performance.now() - store.menuClosed.at < 500) {
        swallowClick = false;
        return;
      }
      toggle();
    };
    const dbl = () => !compact && performance.now() - touchedAt > 1000 && toggleFullscreen();
    v.addEventListener("click", click);
    v.addEventListener("dblclick", dbl);
    offVideo.push(() => v.removeEventListener("click", click), () => v.removeEventListener("dblclick", dbl));
    v.volume = volume;
    v.muted = muted;
    v.defaultPlaybackRate = rate;
    v.playbackRate = rate;
    paused = v.paused;
    inPip = videoInPip(v);
    el = v;
    return () => {
      if (ownsVideo(me)) detachVideo();
      parkVideo(host);
    };
  }

  // Sumber, poster dan subtitle diatur langsung pada elemen bersama.
  $effect(() => {
    const v = el;
    const s = src;
    if (!v || !s) return;
    if (v.getAttribute("src") !== s) v.src = s;
  });

  $effect(() => {
    const v = el;
    if (!v) return;
    v.poster = audioOnly ? "" : (poster ?? "");
  });

  $effect(() => {
    const v = el;
    const list = tracks;
    if (!v) return;
    v.querySelectorAll("track").forEach((t) => t.remove());
    for (const t of list) {
      const tr = document.createElement("track");
      tr.kind = "subtitles";
      tr.srclang = t.lang;
      tr.label = subtitleLabel(t.lang);
      tr.src = t.src!;
      tr.addEventListener("load", applySubtitles);
      v.appendChild(tr);
    }
    applySubtitles();
  });

  // ---------- Disimpan di menu kiri (komputer) atau di atas navbar bawah (HP) ----------

  const minimizeLabel = $derived(store.narrow ? "Perkecil, tetap diputar" : "Perkecil ke menu kiri, tetap diputar");

  let wrapperHeight = $state(0);
  let dockRect = $state<{ left: number; top: number; width: number } | null>(null);

  $effect(() => {
    if (docked && wrapperHeight) store.dockHeight = wrapperHeight;
  });

  // Pemutar diletakkan tepat di atas ruang kosong yang disiapkan menu kiri.
  $effect(() => {
    if (!docked) {
      dockRect = null;
      return;
    }
    let observer: ResizeObserver | undefined;
    let slot: HTMLElement | null = null;
    const measure = () => {
      if (!slot) return;
      const r = slot.getBoundingClientRect();
      dockRect = { left: r.left, top: r.top, width: r.width };
    };
    tick().then(() => {
      slot = document.getElementById("player-dock");
      if (!slot) return;
      measure();
      observer = new ResizeObserver(measure);
      observer.observe(slot);
      // Isi di bawah ruang ini (tombol pembaruan, navbar bawah) bisa berubah dan menggeser posisinya.
      const around = slot.closest("[data-bottom-ui]") ?? slot.parentElement;
      if (around) observer.observe(around);
      observer.observe(document.body);
    });
    window.addEventListener("resize", measure);
    return () => {
      observer?.disconnect();
      window.removeEventListener("resize", measure);
    };
  });

  // ---------- Halaman tonton: daftar video lain ----------

  const others = $derived(watchList.filter((v) => v.id !== video.id));
  let showDescription = $state(false);
  /** Tanggal unggah dari yt-dlp (YYYYMMDD) dalam bahasa Indonesia. */
  const uploaded = $derived.by(() => {
    const d = video.uploadDate;
    if (!d || !/^\d{8}$/.test(d)) return null;
    const date = new Date(Number(d.slice(0, 4)), Number(d.slice(4, 6)) - 1, Number(d.slice(6, 8)));
    return date.toLocaleDateString("id-ID", { day: "numeric", month: "short", year: "numeric" });
  });

  // Pindah menu dari menu kiri (atau tombol lain) saat halaman tonton terbuka: perkecil pemutar.
  let seenRoute = untrack(() => store.route);
  $effect(() => {
    const r = store.route;
    if (r === seenRoute) return;
    seenRoute = r;
    untrack(() => store.leaveWatch());
  });

  let stopListening: (() => void) | undefined;

  onMount(() => {
    // Yang tersimpan dulu (juga saat offline), lalu diperbarui bila sudah waktunya.
    if (!video.remote) {
      api
        .videoMarks(video.id)
        .then((m) => {
          marks = m;
          return api.refreshVideoMarks(video.id);
        })
        .then((m) => (marks = m))
        .catch(() => {});
    }
    if (store.upNext.some((v) => v.id === video.id)) store.removeFromQueue(video.id);
    saveTimer = setInterval(() => !paused && savePosition(), 5000);
    poke();
    api.isFullscreen().then((f) => (fullscreen = f)).catch(() => {});
    setupMediaSession();
    stopListening = listenPlayerActions(onPlayerAction);
    if (queue.length <= 1) {
      api
        .listVideos({ sort: "newest" })
        .then((v) => (library = v))
        .catch(() => {});
    }
    if (!heights.length) {
      api
        .availableHeights(video.id)
        .then((h) => (heights = h))
        .catch(() => {});
    }
  });

  onDestroy(() => {
    clearTimeout(skipTimer);
    clearInterval(saveTimer);
    clearInterval(countdownTimer);
    clearTimeout(hideTimer);
    clearTimeout(spaceTimer);
    clearTimeout(tapTimer);
    clearTimeout(androidTimer);
    stopListening?.();
    if (!store.player) clearAndroidPlayer();
    // Video berikutnya sudah mengambil alih elemen bersama: jangan sentuh medianya.
    if (!ownsVideo(me)) return;
    savePosition();
    stopped = true;
    if (!store.player && el) {
      // Pemutar ditutup: hentikan media sepenuhnya, termasuk yang sedang di jendela PiP.
      clearMediaSession();
      exitPip();
      el.pause();
      el.removeAttribute("src");
      el.load();
    }
    detachVideo();
    releaseVideo(me);
  });

  const progress = $derived(duration ? (current / duration) * 100 : 0);
</script>

<svelte:window {onkeydown} {onkeyup} onblur={endFastHold} onpointerdowncapture={onWindowPointerDown} onresize={() => androidTick++} />

<div
  class={watch
    ? `fixed inset-y-0 right-0 z-30 overflow-y-auto bg-bg text-fg ${store.narrow ? "" : "left-60"}`
    : docked
        ? `fixed z-40 overflow-hidden rounded-xl bg-black text-white shadow-xl ring-1 ring-white/10 ${bar ? "flex flex-wrap items-center" : ""}`
        : `fixed inset-0 bg-black text-white ${nativePip ? "z-[200]" : "z-50"}`}
  style={docked ? (dockRect ? `left:${dockRect.left}px;top:${dockRect.top}px;width:${dockRect.width}px` : "visibility:hidden") : undefined}
  bind:clientHeight={wrapperHeight}
  onscroll={() => androidTick++}
  transition:fade={{ duration: 220 }}
  role="application"
  aria-label="Pemutar video"
>
  {#if watch}
    <div data-tauri-drag-region class="sticky top-0 z-10 h-7 w-full bg-bg/80 backdrop-blur"></div>
  {/if}
  <div class={watch ? "mx-auto grid max-w-[1700px] grid-cols-1 gap-8 px-3 pb-12 md:px-8 xl:grid-cols-[minmax(0,1fr)_380px]" : "contents"}>
    <div class={watch ? "min-w-0" : "contents"}>
      {#if watch}
        <div class="mb-4 flex items-center gap-2">
          <button class="btn-soft h-9" onclick={back} title={paused ? "Kembali" : store.narrow ? "Kembali (tetap diputar)" : "Kembali (tetap diputar di menu kiri)"}>
            <ArrowLeft class="size-4" /> Kembali
          </button>
          <button class="btn-soft ml-auto h-9" onclick={minimize} title={minimizeLabel}>
            {#if store.narrow}<ChevronDown class="size-4" /> Perkecil{:else}<PanelLeftClose class="size-4" /> Perkecil ke menu{/if}
          </button>
        </div>
      {/if}
      <div
        class={watch
          ? `relative aspect-video w-full overflow-hidden rounded-2xl bg-black text-white ${controlsVisible ? "" : "cursor-none"}`
          : compact
            ? bar && !audioOnly
              ? "relative w-[100px] shrink-0"
              : "relative"
            : `absolute inset-0 ${controlsVisible ? "" : "cursor-none"}`}
        style="touch-action: manipulation"
        onclick={onSurfaceClick}
        onmousemove={() => !compact && poke()}
        oncontextmenu={videoContextMenu}
        bind:clientHeight={surfaceHeight}
        role="presentation"
      >
  <div class={compact ? (audioOnly ? "relative h-0" : "group/mini relative aspect-video") : "absolute inset-0"}>
    {#if src}
      <!-- Elemen <video> bersama (lihat media.ts) dipasang di sini, supaya PiP tetap jalan saat ganti video. -->
      <div class="absolute inset-0 {compact && audioOnly ? 'hidden' : ''}" {@attach attachVideo}></div>
    {:else if !compact}
      <div class="absolute inset-0">
        {#if poster}<img src={poster} alt="" class="size-full object-cover opacity-40 blur-sm" />{/if}
      </div>
    {/if}

    {#if compact && !audioOnly}
      {#if inPip}
        <div class="pointer-events-none absolute inset-0 grid place-items-center bg-black/80 text-center text-xs text-white/70">
          <div class="flex flex-col items-center gap-2"><PictureInPicture2 class="size-6" /> Diputar di Picture in Picture</div>
        </div>
      {/if}
      {#if bar}
        <button class="absolute inset-0" onclick={() => store.expandPlayer()} aria-label="Buka halaman tonton"></button>
      {:else}
      <!-- Kontrol mini di atas video -->
      <div class="absolute inset-0 flex items-center justify-center {docked ? 'gap-1' : 'gap-2'} bg-black/40 opacity-0 transition-opacity group-hover/mini:opacity-100">
        <button class="icon-btn {docked ? 'size-8' : 'size-10'} bg-white/15 text-white hover:bg-white/25 hover:text-white" onclick={() => seekBy(-10)} aria-label="Mundur 10 detik">
          <RotateCcw class="size-4" />
        </button>
        <button class="icon-btn {docked ? 'size-10' : 'size-12'} bg-white/90 text-black hover:bg-white hover:text-black" onclick={toggle} aria-label={paused ? "Putar" : "Jeda"}>
          {#if paused}<Play class="ml-0.5 size-5 fill-current" />{:else}<Pause class="size-5 fill-current" />{/if}
        </button>
        <button class="icon-btn {docked ? 'size-8' : 'size-10'} bg-white/15 text-white hover:bg-white/25 hover:text-white" onclick={() => seekBy(10)} aria-label="Maju 10 detik">
          <RotateCw class="size-4" />
        </button>
        <button
          class="icon-btn absolute left-2 top-2 size-8 bg-black/50 text-white hover:bg-black/70 hover:text-white"
          onclick={() => store.expandPlayer()}
          aria-label="Buka halaman tonton"
          title="Buka halaman tonton"
        >
          <Maximize2 class="size-4" />
        </button>
        <button class="icon-btn absolute right-2 top-2 size-8 bg-black/50 text-white hover:bg-black/70 hover:text-white" onclick={close} aria-label="Tutup pemutar" title="Tutup">
          <X class="size-4" />
        </button>
      </div>
      {/if}
    {/if}
  </div>

        {#if !compact && !(nativePip && !audioOnly)}
    {#if audioOnly}
      <div class="pointer-events-none absolute inset-0 grid place-items-center">
        <div class="flex size-full flex-col items-center justify-center">
          {#if poster}
            <img src={poster} alt="" class="{watch ? 'max-h-[70%] max-w-[60%] rounded-2xl' : 'w-[420px] rounded-3xl'} shadow-2xl ring-1 ring-white/10" />
          {:else}
            <div class="grid size-48 place-items-center rounded-3xl bg-white/5"><Music class="size-16 text-white/50" /></div>
          {/if}
        </div>
      </div>
    {/if}

    {#if inPip}
      <div class="absolute inset-0 grid place-items-center text-center">
        <div class="flex flex-col items-center gap-3 text-white/70">
          <PictureInPicture2 class="size-10" />
          <p class="text-sm">Video sedang diputar di jendela Picture in Picture.</p>
          <button class="btn bg-white/10 text-white hover:bg-white/20" onclick={togglePip}>Kembalikan ke sini</button>
        </div>
      </div>
    {/if}

    {#if loadError || !src}
      <div class="absolute inset-0 grid place-items-center p-10 text-center">
        <div>
          <p class="font-display text-xl font-semibold">Video tidak dapat diputar</p>
          <p class="mx-auto mt-2 max-w-md text-sm text-white/70">{loadError ?? "Pratinjau browser tidak bisa memutar berkas lokal. Jalankan lewat Tauri."}</p>
          {#if converting}
            <div class="mx-auto mt-6 w-72">
              <div class="h-1.5 overflow-hidden rounded-full bg-white/15">
                <div class="h-full rounded-full bg-white transition-[width] duration-300" style="width: {converting.percent}%"></div>
              </div>
              <p class="mt-2 text-xs text-white/70">{converting.stage} · {Math.round(converting.percent)}%</p>
            </div>
          {:else}
            <div class="mt-6 flex justify-center gap-2">
              {#if convertable && loadError}
                <button class="btn bg-white text-black hover:bg-white/90" onclick={convertToMp4}>Ubah ke MP4</button>
              {/if}
              <button class="btn bg-white/10 text-white hover:bg-white/20" onclick={close}>Kembali ke galeri</button>
            </div>
          {/if}
        </div>
      </div>
    {/if}

    {#if flash}
      <div
        class="pointer-events-none absolute inset-y-0 grid place-items-center {flash.side === 1 ? 'right-0 w-2/5' : flash.side === -1 ? 'left-0 w-2/5' : 'inset-x-0'}"
        transition:fade={{ duration: 150 }}
      >
        <div class="flex flex-col items-center gap-1 rounded-full bg-black/50 p-5 backdrop-blur">
          {#if flash.icon === "play"}<Play class="size-9 fill-current" />
          {:else if flash.icon === "pause"}<Pause class="size-9 fill-current" />
          {:else if flash.icon === "fwd"}<RotateCw class="size-9" />
          {:else if flash.icon === "back"}<RotateCcw class="size-9" />
          {:else}<Volume2 class="size-9" />{/if}
          {#if flash.text}<span class="text-xs font-semibold">{flash.text}</span>{/if}
        </div>
      </div>
    {/if}

    {#if fastHold}
      <div class="pointer-events-none absolute left-1/2 top-5 z-10 -translate-x-1/2 rounded-full bg-black/65 px-3.5 py-1.5 text-sm font-semibold text-white backdrop-blur" transition:fade={{ duration: 120 }}>
        Kecepatan 2x
      </div>
    {/if}

    {#if !watch}
    <!-- Bilah atas -->
    <div
      class="absolute inset-x-0 top-0 flex items-start gap-4 bg-gradient-to-b from-black/80 to-transparent px-8 pb-16 pt-10 transition-opacity duration-300 {controlsVisible
        ? 'opacity-100'
        : 'pointer-events-none opacity-0'}"
      data-tauri-drag-region
    >
      <button
        class="icon-btn size-10 bg-white/10 text-white hover:bg-white/20 hover:text-white"
        onclick={back}
        aria-label="Kembali"
        title="Keluar dari layar penuh"
      >
        <ArrowLeft class="size-5" />
      </button>
      <div class="min-w-0 flex-1" data-tauri-drag-region>
        <p class="truncate font-display text-xl font-semibold">{video.title}</p>
        <p class="mt-0.5 text-sm text-white/60">{video.channel}</p>
      </div>
      <button
        class="icon-btn size-10 bg-white/10 text-white hover:bg-white/20 hover:text-white"
        onclick={() => (store.inspecting = video)}
        aria-label="Detail berkas"
        title="Detail berkas (I)"
      >
        <Info class="size-5" />
      </button>
      <button
        class="icon-btn size-10 bg-white/10 hover:bg-white/20 {video.favorite ? 'text-accent hover:text-accent' : 'text-white hover:text-white'}"
        onclick={() => store.toggleFavorite(video)}
        aria-label="Favorit"
      >
        <Heart class="size-5 {video.favorite ? 'fill-current' : ''}" />
      </button>
    </div>
    {/if}

    {#if resumeNotice != null}
      <div class="absolute {watch ? 'left-4 top-4' : 'left-8 top-32'} flex items-center gap-3 rounded-2xl bg-black/70 px-4 py-3 text-sm backdrop-blur" transition:fly={{ x: -12, duration: 250 }}>
        Melanjutkan dari {formatDuration(resumeNotice)}
        <button
          class="font-semibold text-accent hover:underline"
          onclick={() => {
            if (el) el.currentTime = 0;
            resumeNotice = null;
          }}>Mulai dari awal</button
        >
      </div>
    {/if}

    {#if skipNotice}
      {const s = $derived(skipNotice)}
      <div class="absolute {watch ? 'left-4 top-4' : 'left-8 top-32'} flex items-center gap-3 rounded-2xl bg-black/70 px-4 py-3 text-sm backdrop-blur" transition:fly={{ x: -12, duration: 250 }}>
        {s.label} dilewati ({formatDuration(s.end - s.start)})
        <button class="font-semibold text-accent hover:underline" onclick={() => undoSkip(s)}>Tonton bagian ini</button>
      </div>
    {/if}

    {#if resumeOffer != null}
      <div class="absolute {watch ? 'left-4 top-4' : 'left-8 top-32'} flex items-center gap-3 rounded-2xl bg-black/70 px-4 py-3 text-sm backdrop-blur" transition:fly={{ x: -12, duration: 250 }}>
        Diputar dari awal
        <button
          class="font-semibold text-accent hover:underline"
          onclick={() => {
            if (el && resumeOffer != null) el.currentTime = resumeOffer;
            resumeOffer = null;
          }}>Lanjutkan dari {formatDuration(resumeOffer)}</button
        >
      </div>
    {/if}

    {#if countdown != null && nextVideo}
      {const nextThumb = $derived(api.fileSrc(nextVideo.thumbnailPath))}
      <div class="absolute {watch ? 'bottom-24 right-4 w-64' : 'bottom-32 right-8 w-80'} overflow-hidden rounded-2xl bg-black/80 ring-1 ring-white/10 backdrop-blur" transition:fly={{ y: 12, duration: 250 }}>
        {#if nextThumb}<img src={nextThumb} alt="" class="aspect-video w-full object-cover" />{/if}
        <div class="p-4">
          <p class="text-xs text-white/60">Berikutnya dalam {countdown} detik</p>
          <p class="mt-1 line-clamp-2 text-sm font-semibold">{nextVideo.title}</p>
          <div class="mt-3 flex gap-2">
            <button class="btn-primary h-9 flex-1" onclick={playNext}><Play class="size-4 fill-current" /> Putar sekarang</button>
            <button class="btn h-9 bg-white/10 text-white hover:bg-white/20" onclick={cancelCountdown}>Batal</button>
          </div>
        </div>
      </div>
    {/if}

    <!-- Kontrol bawah -->
    <div
      class="absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/90 via-black/50 to-transparent {watch ? 'px-4 pb-3 pt-14' : 'px-8 pb-6 pt-20'} transition-opacity duration-300 {controlsVisible
        ? 'opacity-100'
        : 'pointer-events-none opacity-0'}"
    >
      <div
        class="group/bar relative h-5 cursor-pointer"
        role="slider"
        tabindex="-1"
        aria-label="Posisi"
        aria-valuemin={0}
        aria-valuemax={Math.round(duration)}
        aria-valuenow={Math.round(current)}
        onpointerdown={(e) => {
          (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
          seekFromBar(e);
        }}
        onpointermove={(e) => {
          const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
          hoverRatio = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
          if (e.buttons === 1) seekFromBar(e);
        }}
        onpointerleave={() => (hoverRatio = null)}
      >
        <div class="absolute inset-x-0 top-1/2 h-1 -translate-y-1/2 overflow-hidden rounded-full bg-white/20 transition-all group-hover/bar:h-1.5">
          <div class="absolute inset-y-0 left-0 bg-white/30" style="width: {buffered}%"></div>
          <div class="absolute inset-y-0 left-0 bg-accent" style="width: {progress}%"></div>
          {#if duration}
            {#each skips as s (s.start)}
              <!-- Bagian yang akan dilompati -->
              <div class="absolute inset-y-0 bg-emerald-400" style="left: {(s.start / duration) * 100}%; width: {((s.end - s.start) / duration) * 100}%"></div>
            {/each}
            {#each chapters as c (c.start)}
              <!-- Celah di awal tiap bab, seperti di YouTube -->
              {#if c.start > 0}<div class="absolute inset-y-0 w-[3px] -translate-x-1/2 bg-black/80" style="left: {(c.start / duration) * 100}%"></div>{/if}
            {/each}
          {/if}
        </div>
        <div
          class="absolute top-1/2 size-3.5 -translate-x-1/2 -translate-y-1/2 scale-0 rounded-full bg-accent shadow transition-transform group-hover/bar:scale-100"
          style="left: {progress}%"
        ></div>
        {#if hoverRatio != null}
          {const at = $derived(hoverRatio * duration)}
          {const hoverSkip = $derived(skipAt(skips, at))}
          {const hoverChapter = $derived(chapterAt(chapters, at))}
          <div
            class="pointer-events-none absolute bottom-6 max-w-56 rounded-md bg-black/80 px-2 py-1 text-center text-xs"
            style="left: {hoverRatio * 100}%; transform: translateX(-{hoverRatio * 100}%)"
          >
            {#if hoverSkip}<p class="truncate font-semibold text-emerald-400">{hoverSkip.label} (dilewati)</p>{/if}
            {#if hoverChapter}<p class="truncate font-semibold">{hoverChapter.title}</p>{/if}
            <p class="tabular-nums">{formatDuration(at)}</p>
          </div>
        {/if}
      </div>

      <div class="relative mt-3 flex items-center {tight ? 'gap-0.5' : 'gap-2'}" bind:clientWidth={barWidth}>
        {#snippet menuTitle(text: string)}
          <p class="px-3 pb-1 pt-2 text-[11px] font-semibold uppercase tracking-wider text-white/50">{text}</p>
        {/snippet}
        {#snippet backTo(text: string)}
          <button
            class="mb-1 flex h-10 w-full items-center gap-2 rounded-lg border-b border-white/10 px-2 text-left text-sm font-semibold hover:bg-white/10"
            onclick={() => (settingsPage = "main")}
          >
            <ChevronLeft class="size-4" /> {text}
          </button>
        {/snippet}
        {#snippet switchRow(label: string, hint: string, on: boolean, flip: () => void)}
          <button
            class="flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left hover:bg-white/10"
            role="switch"
            aria-checked={on}
            onclick={flip}
          >
            <span class="min-w-0 flex-1">
              <span class="block text-sm">{label}</span>
              <span class="mt-0.5 block text-[11px] leading-snug text-white/50">{hint}</span>
            </span>
            <span class="relative h-5 w-9 shrink-0 rounded-full transition-colors {on ? 'bg-accent' : 'bg-white/25'}">
              <span class="absolute top-0.5 size-4 rounded-full bg-white shadow transition-all {on ? 'left-[18px]' : 'left-0.5'}"></span>
            </span>
          </button>
        {/snippet}
        {#snippet subsList(withTitle: boolean)}
          {#if withTitle}{@render menuTitle("Subtitle")}{/if}
          <button class="flex h-9 w-full items-center gap-2 rounded-lg px-3 text-left text-sm hover:bg-white/10" onclick={() => setSubtitle(null)}>
            <span class="w-4">{#if subtitleLang == null}<Check class="size-4 text-accent" />{/if}</span> Mati
          </button>
          {#each tracks as t (t.path)}
            <button class="flex h-9 w-full items-center gap-2 rounded-lg px-3 text-left text-sm hover:bg-white/10" onclick={() => setSubtitle(t.lang)}>
              <span class="w-4">{#if subtitleLang === t.lang}<Check class="size-4 text-accent" />{/if}</span>
              {subtitleLabel(t.lang)}
            </button>
          {/each}
          {#if subJob}
            <div class="mx-2 my-1 rounded-lg bg-white/5 px-3 py-2 text-xs text-white/70">
              {subJob.status === "running"
                ? "Sedang mencoba mengunduh subtitle…"
                : "Subtitle gagal diunduh dan masuk antrean. Akan dicoba lagi otomatis."}
              {#if subJob.status !== "running"}
                <button
                  class="mt-1 block font-semibold text-accent hover:underline"
                  onclick={() => api.retrySubtitleJob(subJob.videoId, subJob.langs).catch((e) => store.error(e))}>Coba sekarang</button
                >
              {/if}
            </div>
          {/if}
          {#if missingSubs.length}
            <p class="px-3 pb-1 pt-3 text-[11px] font-semibold uppercase tracking-wider text-white/50">Unduh bahasa lain</p>
            {#each missingSubs as o (o.lang)}
              <button
                class="flex h-9 w-full items-center gap-2 rounded-lg px-3 text-left text-sm text-white/45 hover:bg-white/10 hover:text-white/80 disabled:pointer-events-none"
                onclick={() => downloadSub(o.lang)}
                disabled={fetchingSub != null}
                title="Unduh subtitle {o.name}"
              >
                <span class="w-4">
                  {#if fetchingSub === o.lang}<LoaderCircle class="size-4 animate-spin text-white/80" />{:else}<Download class="size-4" />{/if}
                </span>
                <span class="min-w-0 flex-1 truncate">{o.name}</span>
                {#if o.auto}<span class="text-[10px] uppercase tracking-wide">otomatis</span>{/if}
              </button>
            {/each}
          {/if}
        {/snippet}

        {#if menu}
          <!-- Satu panel untuk semua menu kontrol, selalu di atas bilah dan di dalam video. -->
          <div
            bind:this={menuBox}
            class="absolute bottom-full right-0 z-10 mb-2 overflow-y-auto rounded-xl bg-black/90 p-1 text-white ring-1 ring-white/10 backdrop-blur {menu === 'repeat' ? 'w-72' : 'w-64'} max-w-full"
            style="max-height: {Math.max(150, surfaceHeight - 92)}px"
            transition:fly={{ y: 6, duration: 160 }}
            role="menu"
            tabindex="-1"
          >
            {#if menu === "subs"}
              {@render subsList(true)}
            {:else if menu === "repeat"}
              {@render menuTitle("Putar ulang")}
              {@render switchRow("Ulangi video ini", "Diputar lagi dari awal setiap kali selesai", store.repeatOne, () => store.setRepeatOne(!store.repeatOne))}
              {@render switchRow("Ulangi semua", "Setelah video terakhir di daftar, kembali ke yang pertama", store.repeatAll, () => store.setRepeatAll(!store.repeatAll))}
              <div class="mx-2 my-1 h-px bg-white/10"></div>
              {@render switchRow("Putar berikutnya otomatis", "Lanjut ke video berikutnya setelah selesai", autoplay, () => store.saveSettings({ autoplayNext: !autoplay }))}
            {:else if settingsPage === "main"}
              {#snippet settingRow(icon: typeof Captions, label: string, value: string, go: () => void)}
                {const Icon = $derived(icon)}
                <button class="flex h-10 w-full items-center gap-3 rounded-lg px-3 text-left text-sm hover:bg-white/10" onclick={go}>
                  <Icon class="size-4 shrink-0 text-white/70" />
                  <span class="flex-1">{label}</span>
                  <span class="max-w-28 truncate text-xs text-white/60">{value}</span>
                  <ChevronRight class="size-4 shrink-0 text-white/50" />
                </button>
              {/snippet}
              {@render settingRow(Settings2, "Kualitas", qualityLabel(currentFile.label), () => openSettingsPage("quality"))}
              {@render settingRow(Gauge, "Kecepatan", rateLabel(rate), () => openSettingsPage("speed"))}
              {@render settingRow(Captions, "Subtitle", activeSubLabel, () => openSettingsPage("subs"))}
              {#if chapters.length}{@render settingRow(List, "Bab", chapter?.title ?? `${chapters.length} bab`, () => openSettingsPage("chapters"))}{/if}
              {#if (pipSupported && !audioOnly && !showPip) || (mode === "full" && !showMinBtn)}
                <div class="mx-2 my-1 h-px bg-white/10"></div>
              {/if}
              {#if pipSupported && !audioOnly && !showPip}
                <button class="flex h-10 w-full items-center gap-3 rounded-lg px-3 text-left text-sm hover:bg-white/10" onclick={() => ((menu = null), togglePip())}>
                  <PictureInPicture2 class="size-4 text-white/70" /> Picture in Picture
                </button>
              {/if}
              {#if isAndroid && pipSupported && !audioOnly}
                {@render switchRow(
                  "PiP saat keluar aplikasi",
                  "Bila mati, suaranya saja yang tetap jalan",
                  androidPlayer.autoPip,
                  () => androidPlayer.setAutoPip(!androidPlayer.autoPip),
                )}
              {/if}
              {#if mode === "full" && !showMinBtn}
                <button class="flex h-10 w-full items-center gap-3 rounded-lg px-3 text-left text-sm hover:bg-white/10" onclick={minimize}>
                  {#if store.narrow}<ChevronDown class="size-4 text-white/70" /> Perkecil{:else}<PanelLeftClose class="size-4 text-white/70" /> Perkecil ke menu kiri{/if}
                </button>
              {/if}
            {:else if settingsPage === "chapters"}
              {@render backTo("Bab")}
              {#each chapters as c (c.start)}
                <button
                  class="flex w-full items-start gap-3 rounded-lg px-3 py-2 text-left text-sm hover:bg-white/10 {chapter?.start === c.start ? 'text-accent' : ''}"
                  onclick={() => {
                    seekTo(c.start);
                    menu = null;
                  }}
                >
                  <span class="w-12 shrink-0 tabular-nums text-xs leading-5 text-white/60">{formatDuration(c.start)}</span>
                  <span class="min-w-0 flex-1">{c.title}</span>
                </button>
              {/each}
            {:else if settingsPage === "quality"}
              {@render backTo("Kualitas")}
              {#each qualityRows as row (row.label)}
                {const job = $derived(jobs.find((j) => j.quality === row.label))}
                {#if row.file}
                  {const file = $derived(row.file)}
                  <button class="flex h-9 w-full items-center gap-2 rounded-lg px-3 text-left text-sm hover:bg-white/10" onclick={() => switchFile(file)}>
                    <span class="w-4">{#if currentFile.filePath === file.filePath}<Check class="size-4 text-accent" />{/if}</span>
                    <span class="flex-1">{qualityLabel(row.label)}</span>
                  </button>
                {:else}
                  <button
                    class="flex h-9 w-full items-center gap-2 rounded-lg px-3 text-left text-sm text-white/40 hover:bg-white/10 hover:text-white/75 disabled:pointer-events-none"
                    onclick={() => downloadQuality(row.label)}
                    disabled={!!job}
                    title={job ? "Sedang diunduh" : `Unduh ${qualityLabel(row.label)}`}
                  >
                    <span class="w-4"></span>
                    <span class="flex-1">{qualityLabel(row.label)}</span>
                    {#if job}
                      <span class="flex items-center gap-1 text-xs tabular-nums text-white/70">
                        <LoaderCircle class="size-3.5 animate-spin" />{job.status === "queued" ? "antre" : `${Math.floor(job.progress)}%`}
                      </span>
                    {:else}
                      <Download class="size-4" />
                    {/if}
                  </button>
                {/if}
              {/each}
              <p class="px-3 pb-2 pt-1 text-[11px] leading-snug text-white/40">Abu-abu berarti belum diunduh. Klik untuk mengunduh resolusi itu.</p>
            {:else if settingsPage === "speed"}
              {@render backTo("Kecepatan")}
              {#each RATES as r (r)}
                <button class="flex h-9 w-full items-center gap-2 rounded-lg px-3 text-left text-sm hover:bg-white/10" onclick={() => setRate(r)}>
                  <span class="w-4">{#if rate === r}<Check class="size-4 text-accent" />{/if}</span>
                  {rateLabel(r)}
                </button>
              {/each}
              <p class="px-3 pb-2 pt-1 text-[11px] leading-snug text-white/40">Tahan Spasi untuk 2x sementara.</p>
            {:else}
              {@render backTo("Subtitle")}
              {@render subsList(false)}
            {/if}
          </div>
        {/if}

        <button class="icon-btn size-11 shrink-0 text-white hover:bg-white/10 hover:text-white" onclick={toggle} aria-label={paused ? "Putar" : "Jeda"}>
          {#if paused}<Play class="size-6 fill-current" />{:else}<Pause class="size-6 fill-current" />{/if}
        </button>
        {#if showSeek}
          <button class="icon-btn size-10 shrink-0 text-white/80 hover:bg-white/10 hover:text-white" onclick={() => seekBy(-10)} aria-label="Mundur 10 detik" title="Mundur 10 detik (←)">
            <RotateCcw class="size-5" />
          </button>
          <button class="icon-btn size-10 shrink-0 text-white/80 hover:bg-white/10 hover:text-white" onclick={() => seekBy(10)} aria-label="Maju 10 detik" title="Maju 10 detik (→)">
            <RotateCw class="size-5" />
          </button>
        {/if}
        {#if nextVideo}
          <button class="icon-btn size-10 shrink-0 text-white/80 hover:bg-white/10 hover:text-white" onclick={playNext} aria-label="Video berikutnya" title="Berikutnya (N)">
            <SkipForward class="size-5" />
          </button>
        {/if}
        <div class="group/vol flex shrink-0 items-center">
          <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={() => setVolume(muted ? volume || 1 : 0)} aria-label="Bisukan" title="Bisukan (M)">
            {#if muted || volume === 0}<VolumeX class="size-5" />{:else}<Volume2 class="size-5" />{/if}
          </button>
          <input
            type="range"
            min="0"
            max="1"
            step="0.01"
            value={muted ? 0 : volume}
            oninput={(e) => setVolume(Number(e.currentTarget.value))}
            class="w-0 accent-[var(--accent)] opacity-0 transition-all duration-300 group-hover/vol:opacity-100 {tight ? 'group-hover/vol:w-14 focus:w-14' : 'group-hover/vol:w-24 focus:w-24'} focus:opacity-100"
            aria-label="Volume"
          />
        </div>
        <span class="min-w-0 truncate whitespace-nowrap tabular-nums text-white/80 {tight ? 'ml-1 text-xs' : 'ml-2 text-sm'}">{formatDuration(current)} / {formatDuration(duration)}</span>
        {#if chapter && barWidth >= 660}
          <button
            class="flex min-w-0 shrink items-center gap-1 rounded-full px-2 py-1 text-sm text-white/80 hover:bg-white/10 hover:text-white"
            onclick={() => {
              const open = menu === "settings" && settingsPage === "chapters";
              menu = open ? null : "settings";
              openSettingsPage("chapters");
            }}
            data-menu-toggle
            title="Daftar bab"
          >
            <span class="truncate">{chapter.title}</span><ChevronRight class="size-4 shrink-0" />
          </button>
        {/if}

        <div class="ml-auto flex shrink-0 items-center gap-0.5">
          {#if roomy}
            <!-- Putar berikutnya otomatis (di layar sempit pindah ke menu Putar ulang) -->
            <button
              class="flex h-10 items-center gap-2 rounded-full px-3 text-xs font-semibold hover:bg-white/10 {autoplay ? 'text-white' : 'text-white/60'}"
              onclick={() => store.saveSettings({ autoplayNext: !autoplay })}
              role="switch"
              aria-checked={autoplay}
              aria-label="Putar berikutnya otomatis"
              title={autoplay ? "Putar berikutnya otomatis: nyala" : "Putar berikutnya otomatis: mati"}
            >
              <span class="relative h-4 w-7 rounded-full transition-colors {autoplay ? 'bg-accent' : 'bg-white/25'}">
                <span class="absolute top-0.5 size-3 rounded-full bg-white transition-all {autoplay ? 'left-3.5' : 'left-0.5'}"></span>
              </span>
              Otomatis
            </button>
          {/if}
          <!-- Putar ulang: satu tombol, pilihannya di dalam menu -->
          <button
            class="icon-btn size-10 hover:bg-white/10 {store.repeatOne || store.repeatAll ? 'text-accent hover:text-accent' : 'text-white/80 hover:text-white'} {menu === 'repeat' ? 'bg-white/10' : ''}"
            onclick={() => (menu = menu === "repeat" ? null : "repeat")}
            data-menu-toggle
            aria-haspopup="menu"
            aria-expanded={menu === "repeat"}
            aria-label="Putar ulang"
            title={store.repeatOne ? "Putar ulang: video ini" : store.repeatAll ? "Putar ulang: semua" : "Putar ulang: mati"}
          >
            {#if store.repeatOne}<Repeat1 class="size-5" />{:else}<Repeat class="size-5" />{/if}
          </button>
          {#if showCC}
            <button
              class="icon-btn size-10 hover:bg-white/10 {subtitleLang && tracks.some((t) => t.lang === subtitleLang)
                ? 'text-accent hover:text-accent'
                : 'text-white/80 hover:text-white'} {menu === 'subs' ? 'bg-white/10' : ''}"
              onclick={openSubsMenu}
              data-menu-toggle
              aria-haspopup="menu"
              aria-expanded={menu === "subs"}
              aria-label="Subtitle"
              title="Subtitle (C)"
            >
              <Captions class="size-5" />
            </button>
          {/if}
          <!-- Pengaturan: kualitas, kecepatan, subtitle (dan tombol yang tidak muat) -->
          <button
            class="relative flex h-10 shrink-0 items-center gap-1.5 rounded-full text-white/80 hover:bg-white/10 hover:text-white {showQualityText ? 'px-3' : 'w-10 justify-center'} {menu === 'settings' ? 'bg-white/10' : ''}"
            onclick={openSettings}
            data-menu-toggle
            aria-haspopup="menu"
            aria-expanded={menu === "settings"}
            aria-label="Pengaturan pemutar"
            title="Kualitas, kecepatan, subtitle"
          >
            <Settings2 class="size-5" />
            {#if showQualityText}
              <span class="text-xs font-semibold">{qualityLabel(currentFile.label)}{rate !== 1 ? ` · ${rateLabel(rate)}` : ""}</span>
            {:else if qualityBadge || rate !== 1}
              <span class="absolute right-0.5 top-1 rounded bg-accent px-1 text-[9px] font-bold leading-[13px] text-white">{rate !== 1 ? rateLabel(rate) : qualityBadge}</span>
            {/if}
          </button>
          {#if pipSupported && !audioOnly && showPip}
            <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={togglePip} aria-label="Picture in Picture" title="Picture in Picture (P)">
              <PictureInPicture2 class="size-5" />
            </button>
          {/if}
          {#if showMinBtn}
            <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={minimize} aria-label={store.narrow ? "Perkecil" : "Perkecil ke menu kiri"} title={minimizeLabel}>
              {#if store.narrow}<ChevronDown class="size-5" />{:else}<PanelLeftClose class="size-5" />{/if}
            </button>
          {/if}
          <button
            class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white"
            onclick={toggleFullscreen}
            aria-label={mode === "full" ? "Keluar dari layar penuh" : "Layar penuh"}
            title={mode === "full" ? "Keluar dari layar penuh (F)" : "Layar penuh (F)"}
          >
            {#if mode === "full"}<Minimize class="size-5" />{:else}<Maximize class="size-5" />{/if}
          </button>
        </div>
      </div>
      {#if !watch}
        <p class="mt-2 text-center text-[11px] text-white/40">
        Spasi putar/jeda · tahan Spasi 2x · ←/→ 10 dtk · ↑/↓ volume · F layar penuh · C subtitle · P PiP · I detail · N berikutnya · klik kanan untuk menu · Esc keluar dari layar penuh
      </p>
      {/if}
    </div>
        {/if}
      </div>

  {#if compact}
    <!-- Bilah info pemutar mini -->
    <div class="flex items-center {bar ? 'h-14 min-w-0 flex-1 gap-1 pl-3 pr-1' : docked ? 'relative gap-1.5 px-2.5 py-2' : 'relative gap-3 px-3 py-2.5'}">
      {#if audioOnly && !docked}
        <button class="relative grid size-12 shrink-0 place-items-center overflow-hidden rounded-lg bg-white/10" onclick={() => store.expandPlayer()} aria-label="Perbesar pemutar">
          {#if poster}<img src={poster} alt="" class="size-full object-cover" />{:else}<Music class="size-5 text-white/60" />{/if}
        </button>
      {/if}
      <button class="min-w-0 flex-1 text-left" onclick={() => store.expandPlayer()} title="Buka pemutar">
        <p class="truncate {docked && !bar ? 'text-xs' : 'text-[13px]'} font-semibold">{video.title}</p>
        <p class="truncate text-[11px] text-white/60">
          {docked ? `${formatDuration(current)} / ${formatDuration(duration)}` : `${video.channel} · ${formatDuration(current)} / ${formatDuration(duration)}`}
        </p>
      </button>
      <button class="icon-btn {bar ? 'size-11' : docked ? 'size-8' : 'size-9'} shrink-0 text-white hover:bg-white/10 hover:text-white" onclick={toggle} aria-label={paused ? "Putar" : "Jeda"}>
        {#if paused}<Play class="size-4 fill-current" />{:else}<Pause class="size-4 fill-current" />{/if}
      </button>
      {#if nextVideo && !docked}
        <button class="icon-btn size-9 text-white/80 hover:bg-white/10 hover:text-white" onclick={playNext} aria-label="Video berikutnya">
          <SkipForward class="size-4" />
        </button>
      {/if}
      {#if audioOnly || bar}
        <button class="icon-btn {bar ? 'size-11' : docked ? 'size-8' : 'size-9'} shrink-0 text-white/80 hover:bg-white/10 hover:text-white" onclick={close} aria-label="Tutup pemutar">
          <X class="size-4" />
        </button>
      {/if}
      <div class="absolute inset-x-0 bottom-0 h-0.5 bg-white/15">
        <div class="h-full bg-accent" style="width: {progress}%"></div>
      </div>
    </div>
    {#if countdown != null && nextVideo}
      <div class="flex w-full items-center gap-2 border-t border-white/10 px-3 py-2 text-xs text-white/70">
        <span class="min-w-0 flex-1 truncate">Berikutnya dalam {countdown} dtk: {nextVideo.title}</span>
        <button class="font-semibold text-accent hover:underline" onclick={cancelCountdown}>Batal</button>
      </div>
    {/if}
  {/if}

      {#if watch}
        <div class="mt-5">
          <h1 class="font-display text-2xl font-semibold leading-snug">{video.title}</h1>
          <div class="mt-3 flex flex-wrap items-center gap-3">
            <p class="text-sm text-muted">{video.channel}{uploaded ? ` · ${uploaded}` : ""}</p>
            <div class="flex gap-2 {store.narrow ? 'flex-wrap whitespace-nowrap' : 'ml-auto'}">
              {#if store.party}
                <button class="btn-soft h-9 text-accent" onclick={() => (store.partyPicker = true)} title="Nonton bareng">
                  <Users class="size-4" />
                  {store.party.role === "host" ? `Nonton bareng · ${store.party.members.length} ikut` : `Bersama ${store.party.hostName}`}
                </button>
              {:else if !video.remote}
                <button class="btn-soft h-9" onclick={() => (store.partyPicker = true)} title="Nonton bareng dengan perangkat lain di jaringan yang sama">
                  <Users class="size-4" /> Nonton bareng
                </button>
              {/if}
              {#if !video.remote}
                <button class="btn-soft h-9" onclick={() => (store.sharing = { videos: [video] })} title="Kirim ke perangkat lain di jaringan yang sama">
                  <Send class="size-4" /> Kirim
                </button>
                <button class="btn-soft h-9 {video.favorite ? 'text-accent' : ''}" onclick={() => store.toggleFavorite(video)}>
                  <Heart class="size-4 {video.favorite ? 'fill-current' : ''}" />
                  {video.favorite ? "Favorit" : "Tambah favorit"}
                </button>
                <button class="btn-soft h-9" onclick={() => (store.inspecting = video)} title="Detail berkas (I)">
                  <Info class="size-4" /> Detail berkas
                </button>
              {/if}
            </div>
          </div>
          {#if video.description}
            <div class="card mt-4 p-4">
              <p class="whitespace-pre-wrap select-text text-sm text-muted {showDescription ? '' : 'line-clamp-3'}">{video.description}</p>
              <button class="mt-2 text-xs font-semibold text-fg hover:underline" onclick={() => (showDescription = !showDescription)}>
                {showDescription ? "Tampilkan lebih sedikit" : "Selengkapnya"}
              </button>
            </div>
          {/if}
          {#if !store.narrow}
          <p class="mt-4 text-[11px] text-muted/70">
            Spasi putar/jeda · tahan Spasi 2x · ←/→ 10 dtk · ↑/↓ volume · F layar penuh · C subtitle · P PiP · I detail · N berikutnya · klik kanan untuk menu · Esc kembali
          </p>
          {/if}
        </div>
      {/if}
    </div>

    {#if watch}
      <aside class="min-w-0">
        {#if store.upNext.length}
          <div class="card mb-5 p-3">
            <div class="mb-2 flex items-center gap-2">
              <ListVideo class="size-4 text-accent" />
              <p class="text-xs font-semibold uppercase tracking-wider text-muted">Antrean putar · {store.upNext.length}</p>
              <button class="ml-auto text-xs font-semibold text-muted hover:text-fg" onclick={() => store.clearQueue()}>Kosongkan</button>
            </div>
            <div class="flex flex-col gap-1">
              {#each store.upNext as q, i (q.id)}
                {const qThumb = $derived(api.fileSrc(q.thumbnailPath))}
                <div class="group/q flex items-center gap-2 rounded-lg p-1 hover:bg-fg/5">
                  <span class="w-4 shrink-0 text-center text-[11px] tabular-nums text-muted">{i + 1}</span>
                  <button class="flex min-w-0 flex-1 items-center gap-2 text-left" onclick={() => store.play(q, watchList)} title="Putar sekarang">
                    <div class="aspect-video w-20 shrink-0 overflow-hidden rounded-md bg-fg/5">
                      {#if qThumb}<img src={qThumb} alt="" class="size-full object-cover" loading="lazy" />{/if}
                    </div>
                    <span class="line-clamp-2 text-[12px] font-medium leading-snug">{q.title}</span>
                  </button>
                  <div class="flex shrink-0 flex-col opacity-0 transition-opacity group-hover/q:opacity-100">
                    <button class="icon-btn size-6" onclick={() => store.moveInQueue(q.id, -1)} disabled={i === 0} aria-label="Naikkan"><ChevronUp class="size-3.5" /></button>
                    <button class="icon-btn size-6" onclick={() => store.moveInQueue(q.id, 1)} disabled={i === store.upNext.length - 1} aria-label="Turunkan"><ChevronDown class="size-3.5" /></button>
                  </div>
                  <button class="icon-btn size-7 shrink-0 opacity-0 transition-opacity group-hover/q:opacity-100" onclick={() => store.removeFromQueue(q.id)} aria-label="Hapus dari antrean"><X class="size-3.5" /></button>
                </div>
              {/each}
            </div>
          </div>
        {/if}
        <p class="mb-3 text-xs font-semibold uppercase tracking-wider text-muted">{queue.length > 1 ? "Berikutnya di daftar" : "Video lain"}</p>
        {#if others.length === 0}
          <p class="text-sm text-muted">Belum ada video lain.</p>
        {/if}
        <div class="flex flex-col gap-2">
          {#each others as v (v.id)}
            {const thumb = $derived(api.fileSrc(v.thumbnailPath))}
            <button
              class="flex gap-3 rounded-xl p-1.5 text-left transition-colors hover:bg-fg/5"
              onclick={() => store.play(v, watchList)}
              oncontextmenu={(e) => store.openContextMenu(e, videoMenu(v, { play: () => store.play(v, watchList) }))}
            >
              <div class="relative aspect-video w-40 shrink-0 overflow-hidden rounded-lg bg-fg/5">
                {#if thumb}
                  <img src={thumb} alt="" class="size-full object-cover" loading="lazy" />
                {:else}
                  <div class="grid size-full place-items-center"><Music class="size-5 text-muted" /></div>
                {/if}
                <span class="absolute bottom-1 right-1 rounded bg-black/75 px-1 text-[10px] font-semibold tabular-nums text-white">{formatDuration(v.duration)}</span>
                {#if v.id === nextVideo?.id}
                  <span class="absolute left-1 top-1 rounded bg-accent px-1 text-[10px] font-semibold text-white">Berikutnya</span>
                {/if}
              </div>
              <div class="min-w-0 flex-1 py-0.5">
                <p class="line-clamp-2 text-[13px] font-semibold leading-snug text-fg">{v.title}</p>
                <p class="mt-1 truncate text-xs text-muted">{v.channel}</p>
              </div>
            </button>
          {/each}
        </div>
      </aside>
    {/if}
  </div>
</div>
