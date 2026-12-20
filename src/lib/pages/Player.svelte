<script lang="ts">
  import {
    ArrowLeft,
    Captions,
    Check,
    Download,
    Heart,
    Info,
    LoaderCircle,
    Maximize,
    Maximize2,
    Minimize,
    Music,
    PanelBottomClose,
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
  import { api } from "../api";
  import { formatDuration, qualityLabel, qualityRank, subtitleLabel } from "../format";
  import { store } from "../store.svelte";
  import type { Quality, Subtitle, SubtitleOption, VideoFile } from "../types";

  // Komponen ini di-mount ulang setiap video berganti (lihat {#key} di App.svelte),
  // tapi TIDAK di-unmount saat pengguna kembali ke galeri: pemutar hanya diperkecil
  // ("mini") supaya video/musik tetap berputar dan hanya ada satu elemen <video>.
  const session = store.player!;
  const video = session.video;
  const queue = session.queue;
  const nextVideo = (() => {
    const i = queue.findIndex((v) => v.id === video.id);
    return i >= 0 && i < queue.length - 1 ? queue[i + 1] : null;
  })();

  const mini = $derived(store.player?.mode === "mini");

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
  let menu = $state<"subs" | "quality" | null>(null);
  let flash = $state<{ icon: "play" | "pause" | "fwd" | "back" | "vol"; text?: string } | null>(null);
  let resumeNotice = $state<number | null>(null);
  let countdown = $state<number | null>(null);
  let loadError = $state<string | null>(null);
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
    if (stopped || pendingSwitch) return;
    if (Math.abs(pos - lastSaved) < 1) return;
    lastSaved = pos;
    video.lastPosition = pos;
    api.savePosition(video.id, pos).catch(() => {});
  }

  function onLoaded() {
    if (!el) return;
    loadError = null;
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
        el.currentTime = pos;
        resumeNotice = pos;
        setTimeout(() => (resumeNotice = null), 6000);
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

  async function openSubsMenu() {
    menu = menu === "subs" ? null : "subs";
    if (menu === "subs" && subOptions == null) {
      subOptions = await api.subtitleOptions(video.id).catch(() => []);
    }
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
    loadError = "Berkas video tidak bisa diputar. Mungkin sudah dipindah atau dihapus dari disk.";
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
    if (!mini) showFlash({ icon: el.paused ? "pause" : "play" });
  }

  function seekBy(delta: number) {
    if (!el) return;
    el.currentTime = Math.min(Math.max(0, el.currentTime + delta), duration);
    if (!mini) showFlash({ icon: delta > 0 ? "fwd" : "back", text: `${Math.abs(delta)} dtk` });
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

  async function toggleFullscreen() {
    fullscreen = !fullscreen;
    try {
      await api.setFullscreen(fullscreen);
    } catch {
      fullscreen = !fullscreen;
    }
  }

  // ---------- Picture in Picture ----------

  type WebkitVideo = HTMLVideoElement & {
    webkitSupportsPresentationMode?: (mode: string) => boolean;
    webkitSetPresentationMode?: (mode: string) => void;
    webkitPresentationMode?: string;
  };

  const pipSupported = $derived.by(() => {
    const v = el as WebkitVideo | undefined;
    return !!v && (document.pictureInPictureEnabled || typeof v.webkitSupportsPresentationMode === "function");
  });

  async function togglePip() {
    const v = el as WebkitVideo | undefined;
    if (!v) return;
    try {
      if (inPip) {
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

  function onPipChange(active: boolean) {
    if (active === inPip) return;
    inPip = active;
    if (active) {
      // Video pindah ke jendela PiP: pemutar di aplikasi diperkecil supaya menu lain bisa dibuka.
      if (fullscreen) toggleFullscreen();
      store.minimizePlayer();
    } else if (el && !el.paused) {
      // Tombol "kembali ke aplikasi" di jendela PiP: tampilkan lagi pemutar penuh.
      store.expandPlayer();
    }
    // Jendela PiP ditutup (video dijeda): tetap di pemutar mini, bisa dilanjutkan atau ditutup.
  }

  // ---------- Navigasi ----------

  /** Kembali ke galeri. Bila sedang berputar, pemutar diperkecil dan tetap jalan. */
  function back() {
    savePosition();
    menu = null;
    if (fullscreen) toggleFullscreen();
    if (el && !el.paused) store.minimizePlayer();
    else close();
  }

  function minimize() {
    menu = null;
    if (fullscreen) toggleFullscreen();
    store.minimizePlayer();
  }

  function close() {
    savePosition();
    if (fullscreen) api.setFullscreen(false).catch(() => {});
    store.stopPlayer();
  }

  function playNext() {
    if (!nextVideo) return;
    clearInterval(countdownTimer);
    savePosition();
    store.player = { video: nextVideo, queue, mode: store.player?.mode ?? "full" };
  }

  function onEnded() {
    // Tandai selesai supaya tidak "lanjut" dari ujung video.
    lastSaved = -10;
    savePosition(0);
    if (nextVideo && (store.settings?.autoplayNext ?? true)) {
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
      if (!paused && !menu) controlsVisible = false;
    }, 2600);
  }

  function seekFromBar(e: MouseEvent | PointerEvent) {
    const bar = e.currentTarget as HTMLElement;
    const rect = bar.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    if (el) el.currentTime = ratio * duration;
  }

  let hoverRatio = $state<number | null>(null);

  function onkeydown(e: KeyboardEvent) {
    // Di mode mini, tombol keyboard dipakai halaman lain (mis. kotak pencarian).
    if (mini || store.inspecting) return;
    if ((e.target as HTMLElement)?.tagName === "INPUT" && (e.target as HTMLInputElement).type === "text") return;
    poke();
    switch (e.key) {
      case " ":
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
        store.inspecting = video;
        break;
      case "Escape":
        if (menu) menu = null;
        else if (fullscreen) toggleFullscreen();
        else back();
        break;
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

  // Mode mini: tutup menu; kembali ke mode penuh: tampilkan kontrol lagi.
  $effect(() => {
    if (mini) untrack(() => (menu = null));
    else untrack(poke);
  });

  onMount(() => {
    saveTimer = setInterval(() => !paused && savePosition(), 5000);
    poke();
    api.isFullscreen().then((f) => (fullscreen = f)).catch(() => {});
    setupMediaSession();
    if (!heights.length) {
      api
        .availableHeights(video.id)
        .then((h) => (heights = h))
        .catch(() => {});
    }
  });

  onDestroy(() => {
    savePosition();
    stopped = true;
    clearInterval(saveTimer);
    clearInterval(countdownTimer);
    clearTimeout(hideTimer);
    clearMediaSession();
    // Hentikan media sepenuhnya, termasuk yang sedang di jendela PiP, supaya
    // tidak ada suara dobel saat video lain dibuka.
    exitPip();
    if (el) {
      el.pause();
      el.removeAttribute("src");
      el.load();
    }
  });

  const progress = $derived(duration ? (current / duration) * 100 : 0);
</script>

<svelte:window {onkeydown} />

<div
  class={mini
    ? "fixed bottom-5 right-5 z-40 w-[380px] overflow-hidden rounded-2xl bg-black text-white shadow-2xl ring-1 ring-white/10"
    : `fixed inset-0 z-50 bg-black text-white ${controlsVisible ? "" : "cursor-none"}`}
  transition:fade={{ duration: 220 }}
  onmousemove={() => !mini && poke()}
  role="application"
  aria-label="Pemutar video"
>
  <div class={mini ? (audioOnly ? "relative h-0" : "group/mini relative aspect-video") : "absolute inset-0"}>
    {#if src}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video
        bind:this={el}
        {src}
        poster={audioOnly ? undefined : poster}
        class="absolute inset-0 size-full object-contain {mini && audioOnly ? 'hidden' : ''}"
        playsinline
        bind:paused
        bind:currentTime={current}
        onloadedmetadata={onLoaded}
        onprogress={() => {
          if (el && el.buffered.length) buffered = (el.buffered.end(el.buffered.length - 1) / duration) * 100;
        }}
        onpause={() => {
          savePosition();
          controlsVisible = true;
        }}
        onended={onEnded}
        onerror={onMediaError}
        onclick={() => (mini ? store.expandPlayer() : toggle())}
        ondblclick={() => !mini && toggleFullscreen()}
      >
        {#each tracks as t (t.path)}
          <track kind="subtitles" srclang={t.lang} label={subtitleLabel(t.lang)} src={t.src} onload={applySubtitles} />
        {/each}
      </video>
    {:else if !mini}
      <div class="absolute inset-0">
        {#if poster}<img src={poster} alt="" class="size-full object-cover opacity-40 blur-sm" />{/if}
      </div>
    {/if}

    {#if mini && !audioOnly}
      {#if inPip}
        <div class="pointer-events-none absolute inset-0 grid place-items-center bg-black/80 text-center text-xs text-white/70">
          <div class="flex flex-col items-center gap-2"><PictureInPicture2 class="size-6" /> Diputar di Picture in Picture</div>
        </div>
      {/if}
      <!-- Kontrol mini di atas video -->
      <div class="absolute inset-0 flex items-center justify-center gap-2 bg-black/40 opacity-0 transition-opacity group-hover/mini:opacity-100">
        <button class="icon-btn size-10 bg-white/15 text-white hover:bg-white/25 hover:text-white" onclick={() => seekBy(-10)} aria-label="Mundur 10 detik">
          <RotateCcw class="size-4" />
        </button>
        <button class="icon-btn size-12 bg-white/90 text-black hover:bg-white hover:text-black" onclick={toggle} aria-label={paused ? "Putar" : "Jeda"}>
          {#if paused}<Play class="ml-0.5 size-5 fill-current" />{:else}<Pause class="size-5 fill-current" />{/if}
        </button>
        <button class="icon-btn size-10 bg-white/15 text-white hover:bg-white/25 hover:text-white" onclick={() => seekBy(10)} aria-label="Maju 10 detik">
          <RotateCw class="size-4" />
        </button>
        <button
          class="icon-btn absolute left-2 top-2 size-8 bg-black/50 text-white hover:bg-black/70 hover:text-white"
          onclick={() => store.expandPlayer()}
          aria-label="Perbesar pemutar"
          title="Perbesar"
        >
          <Maximize2 class="size-4" />
        </button>
        <button class="icon-btn absolute right-2 top-2 size-8 bg-black/50 text-white hover:bg-black/70 hover:text-white" onclick={close} aria-label="Tutup pemutar" title="Tutup">
          <X class="size-4" />
        </button>
      </div>
    {/if}
  </div>

  {#if mini}
    <!-- Bilah info pemutar mini -->
    <div class="relative flex items-center gap-3 px-3 py-2.5">
      {#if audioOnly}
        <button class="relative grid size-12 shrink-0 place-items-center overflow-hidden rounded-lg bg-white/10" onclick={() => store.expandPlayer()} aria-label="Perbesar pemutar">
          {#if poster}<img src={poster} alt="" class="size-full object-cover" />{:else}<Music class="size-5 text-white/60" />{/if}
        </button>
      {/if}
      <button class="min-w-0 flex-1 text-left" onclick={() => store.expandPlayer()} title="Buka pemutar">
        <p class="truncate text-[13px] font-semibold">{video.title}</p>
        <p class="truncate text-[11px] text-white/60">{video.channel} · {formatDuration(current)} / {formatDuration(duration)}</p>
      </button>
      <button class="icon-btn size-9 text-white hover:bg-white/10 hover:text-white" onclick={toggle} aria-label={paused ? "Putar" : "Jeda"}>
        {#if paused}<Play class="size-4 fill-current" />{:else}<Pause class="size-4 fill-current" />{/if}
      </button>
      {#if nextVideo}
        <button class="icon-btn size-9 text-white/80 hover:bg-white/10 hover:text-white" onclick={playNext} aria-label="Video berikutnya">
          <SkipForward class="size-4" />
        </button>
      {/if}
      {#if audioOnly}
        <button class="icon-btn size-9 text-white/80 hover:bg-white/10 hover:text-white" onclick={close} aria-label="Tutup pemutar">
          <X class="size-4" />
        </button>
      {/if}
      <div class="absolute inset-x-0 bottom-0 h-0.5 bg-white/15">
        <div class="h-full bg-accent" style="width: {progress}%"></div>
      </div>
    </div>
    {#if countdown != null && nextVideo}
      <div class="flex items-center gap-2 border-t border-white/10 px-3 py-2 text-xs text-white/70">
        <span class="min-w-0 flex-1 truncate">Berikutnya dalam {countdown} dtk: {nextVideo.title}</span>
        <button class="font-semibold text-accent hover:underline" onclick={cancelCountdown}>Batal</button>
      </div>
    {/if}
  {:else}
    {#if audioOnly}
      <div class="pointer-events-none absolute inset-0 grid place-items-center">
        <div class="flex flex-col items-center">
          {#if poster}
            <img src={poster} alt="" class="w-[420px] rounded-3xl shadow-2xl ring-1 ring-white/10" />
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
          <p class="mt-2 max-w-md text-sm text-white/70">{loadError ?? "Pratinjau browser tidak bisa memutar berkas lokal. Jalankan lewat Tauri."}</p>
          <button class="btn mt-6 bg-white/10 text-white hover:bg-white/20" onclick={close}>Kembali ke galeri</button>
        </div>
      </div>
    {/if}

    {#if flash}
      <div class="pointer-events-none absolute inset-0 grid place-items-center" transition:fade={{ duration: 150 }}>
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
        title={paused ? "Kembali ke galeri" : "Kembali ke galeri (tetap diputar)"}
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

    {#if resumeNotice != null}
      <div class="absolute left-8 top-32 flex items-center gap-3 rounded-2xl bg-black/70 px-4 py-3 text-sm backdrop-blur" transition:fly={{ x: -12, duration: 250 }}>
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

    {#if countdown != null && nextVideo}
      {const nextThumb = $derived(api.fileSrc(nextVideo.thumbnailPath))}
      <div class="absolute bottom-32 right-8 w-80 overflow-hidden rounded-2xl bg-black/80 ring-1 ring-white/10 backdrop-blur" transition:fly={{ y: 12, duration: 250 }}>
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
      class="absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/90 via-black/50 to-transparent px-8 pb-6 pt-20 transition-opacity duration-300 {controlsVisible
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
        </div>
        <div
          class="absolute top-1/2 size-3.5 -translate-x-1/2 -translate-y-1/2 scale-0 rounded-full bg-accent shadow transition-transform group-hover/bar:scale-100"
          style="left: {progress}%"
        ></div>
        {#if hoverRatio != null}
          <div class="absolute -top-8 -translate-x-1/2 rounded-md bg-black/80 px-2 py-1 text-xs tabular-nums" style="left: {hoverRatio * 100}%">
            {formatDuration(hoverRatio * duration)}
          </div>
        {/if}
      </div>

      <div class="mt-3 flex items-center gap-2">
        <button class="icon-btn size-11 text-white hover:bg-white/10 hover:text-white" onclick={toggle} aria-label={paused ? "Putar" : "Jeda"}>
          {#if paused}<Play class="size-6 fill-current" />{:else}<Pause class="size-6 fill-current" />{/if}
        </button>
        <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={() => seekBy(-10)} aria-label="Mundur 10 detik">
          <RotateCcw class="size-5" />
        </button>
        <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={() => seekBy(10)} aria-label="Maju 10 detik">
          <RotateCw class="size-5" />
        </button>
        {#if nextVideo}
          <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={playNext} aria-label="Video berikutnya" title="Berikutnya (N)">
            <SkipForward class="size-5" />
          </button>
        {/if}
        <div class="group/vol flex items-center">
          <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={() => setVolume(muted ? volume || 1 : 0)} aria-label="Bisukan">
            {#if muted || volume === 0}<VolumeX class="size-5" />{:else}<Volume2 class="size-5" />{/if}
          </button>
          <input
            type="range"
            min="0"
            max="1"
            step="0.01"
            value={muted ? 0 : volume}
            oninput={(e) => setVolume(Number(e.currentTarget.value))}
            class="w-0 accent-[var(--accent)] opacity-0 transition-all duration-300 group-hover/vol:w-24 group-hover/vol:opacity-100"
            aria-label="Volume"
          />
        </div>
        <span class="ml-2 text-sm tabular-nums text-white/80">{formatDuration(current)} / {formatDuration(duration)}</span>

        <div class="ml-auto flex items-center gap-1">
          <!-- Subtitle -->
          <div class="relative">
            <button
              class="icon-btn size-10 hover:bg-white/10 {subtitleLang && tracks.some((t) => t.lang === subtitleLang)
                ? 'text-accent hover:text-accent'
                : 'text-white/80 hover:text-white'}"
              onclick={openSubsMenu}
              aria-label="Subtitle"
              title="Subtitle (C)"
            >
              <Captions class="size-5" />
            </button>
            {#if menu === "subs"}
              <div
                class="absolute bottom-12 right-0 max-h-[60vh] w-64 overflow-y-auto rounded-xl bg-black/90 p-1 ring-1 ring-white/10 backdrop-blur"
                transition:fly={{ y: 6, duration: 180 }}
              >
                <p class="px-3 pb-1 pt-2 text-[11px] font-semibold uppercase tracking-wider text-white/50">Subtitle</p>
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
              </div>
            {/if}
          </div>

          <!-- Resolusi -->
          <div class="relative">
            <button
              class="flex h-10 items-center gap-1.5 rounded-full px-3 text-sm font-semibold text-white/80 hover:bg-white/10 hover:text-white"
              onclick={() => (menu = menu === "quality" ? null : "quality")}
              aria-label="Resolusi"
              title="Resolusi"
            >
              <Settings2 class="size-5" />
              <span class="text-xs">{qualityLabel(currentFile.label)}</span>
            </button>
            {#if menu === "quality"}
              <div class="absolute bottom-12 right-0 w-60 rounded-xl bg-black/90 p-1 ring-1 ring-white/10 backdrop-blur" transition:fly={{ y: 6, duration: 180 }}>
                <p class="px-3 pb-1 pt-2 text-[11px] font-semibold uppercase tracking-wider text-white/50">Resolusi</p>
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
              </div>
            {/if}
          </div>

          {#if pipSupported && !audioOnly}
            <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={togglePip} aria-label="Picture in Picture" title="Picture in Picture (P)">
              <PictureInPicture2 class="size-5" />
            </button>
          {/if}
          <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={minimize} aria-label="Putar di latar belakang" title="Perkecil, tetap diputar">
            <PanelBottomClose class="size-5" />
          </button>
          <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={toggleFullscreen} aria-label="Layar penuh" title="Layar penuh (F)">
            {#if fullscreen}<Minimize class="size-5" />{:else}<Maximize class="size-5" />{/if}
          </button>
        </div>
      </div>
      <p class="mt-2 text-center text-[11px] text-white/40">
        Spasi putar/jeda · ←/→ 10 dtk · ↑/↓ volume · F layar penuh · C subtitle · P PiP · I detail · N berikutnya · Esc kembali (tetap diputar)
      </p>
    </div>
  {/if}
</div>
