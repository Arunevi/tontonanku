// State global aplikasi memakai rune Svelte 5.
import { api, isAndroid } from "./api";
import { errorReport } from "./clipboard";
import { errorTitle, toAppError } from "./format";
import type {
  Collection,
  DownloadJob,
  EnqueueResult,
  ImportProgress,
  NetStatus,
  InviteNotice,
  OfferNotice,
  LanStatus,
  Peer,
  Settings,
  SortBy,
  SubtitleJob,
  ToolsProgress,
  ToolsStatus,
  TransferProgress,
  UpdateInfo,
  UpdateProgress,
  StorageLocation,
  MoveProgress,
  FoundBackup,
  InspectResult,
  RestoreResult,
  Video,
} from "./types";
import { formatBytes } from "./format";
import { sharedVideo } from "./media";
import type { Component } from "svelte";

/** Satu baris di menu klik kanan / menu titik tiga. "sep" = garis pemisah. */
export type MenuItem =
  | "sep"
  | {
      label: string;
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      icon?: Component<any>;
      action: () => void;
      danger?: boolean;
      disabled?: boolean;
      /** Tanda centang (untuk pilihan nyala/mati). */
      checked?: boolean;
    };

export interface OpenMenu {
  items: MenuItem[];
  /** Klik kanan: menu muncul di titik ini. */
  x: number;
  y: number;
  /** Menu titik tiga: menu menempel pada tombol ini (di bawahnya, atau di atasnya bila tidak muat). */
  anchor?: DOMRect;
  /** Penanda tombol pembuka, supaya klik kedua pada tombol yang sama menutup menu. */
  key?: string;
}

/** Dialog koleksi bersama: bisa dibuka dari halaman Koleksi, menu kiri, atau klik kanan. */
export type CollectionDialog =
  | { kind: "create"; parentId: number | null }
  | { kind: "rename"; collection: Collection }
  | { kind: "move"; collection: Collection }
  | { kind: "delete"; collection: Collection };

/**
 * - `watch`: halaman tonton (video + daftar video lain), menu kiri tetap terlihat.
 * - `full`: layar penuh.
 * - `dock`: diperkecil ke menu kiri bagian bawah, tetap berputar.
 */
export type PlayerMode = "watch" | "full" | "dock";

/** Isi dialog "Kirim ke perangkat lain". */
export interface ShareTarget {
  videos: Video[];
  /** Diisi bila yang dikirim satu koleksi utuh (beserta subkoleksinya). */
  collection?: Collection;
}

export type Route = "gallery" | "downloads" | "subscriptions" | "collections" | "storage" | "settings";

/** Nonton bareng yang sedang diikuti: sebagai tuan rumah atau anggota. */
export interface Party {
  role: "host" | "member";
  partyId: string;
  hostName: string;
  members: string[];
}

export interface Toast {
  id: number;
  tone: "info" | "success" | "error";
  title: string;
  message?: string;
  action?: { label: string; run: () => void };
  /** Teks yang disalin oleh tombol "Salin" (untuk error). */
  copy?: string;
}

export interface GalleryFilter {
  search: string;
  channel: string | null;
  favoritesOnly: boolean;
  collectionId: number | null;
  sort: SortBy;
}

/**
 * Tampilan HP: layar sempit, atau HP yang diputar mendatar. Jendela di Mac/Windows
 * paling kecil 960 px dan tidak bersentuh, jadi selalu memakai menu kiri.
 */
export const PHONE_QUERY = "(max-width: 767px), (pointer: coarse) and (max-height: 500px)";

class AppStore {
  route = $state<Route>("gallery");
  /** Tampilan HP: navbar bawah menggantikan menu kiri. */
  narrow = $state(typeof window !== "undefined" && window.matchMedia(PHONE_QUERY).matches);
  /** Lembar "Lainnya" di navbar bawah (HP) terbuka. */
  moreOpen = $state(false);
  /** Tinggi navbar bawah beserta pemutar kecil di atasnya (HP), supaya pesan melayang tidak menutupinya. */
  bottomHeight = $state(0);
  settings = $state<Settings | null>(null);
  downloads = $state<DownloadJob[]>([]);
  collections = $state<Collection[]>([]);
  channels = $state<string[]>([]);
  /** Bertambah setiap pustaka berubah, memicu galeri memuat ulang. */
  libraryVersion = $state(0);
  filter = $state<GalleryFilter>({
    search: "",
    channel: null,
    favoritesOnly: false,
    collectionId: null,
    sort: "newest",
  });
  /**
   * Video yang sedang diputar, beserta antrean "berikutnya". `mode` "mini" berarti
   * pemutar diperkecil di pojok dan tetap berputar sementara pengguna membuka menu lain.
   */
  /** `resume`: tombol "Lanjutkan" ditekan, jadi video pendek pun dilanjutkan dari posisi terakhir. */
  player = $state<{ video: Video; queue: Video[]; mode: PlayerMode; resume?: boolean } | null>(null);
  /** Ulangi semua: setelah video terakhir di daftar, kembali ke video pertama. */
  repeatAll = $state(localStorage.getItem("ttk.repeatAll") === "1");
  /** Ulangi video ini terus-menerus (tidak bisa nyala bersamaan dengan "ulangi semua"). */
  repeatOne = $state(localStorage.getItem("ttk.repeatOne") === "1");
  /** Menu klik kanan / titik tiga yang sedang terbuka (hanya satu sekaligus). */
  menu = $state<OpenMenu | null>(null);
  /** Menu terakhir yang ditutup karena klik di luar: tombol pembukanya tidak langsung membukanya lagi. */
  menuClosed: { key?: string; at: number } = { at: 0 };
  collectionDialog = $state<CollectionDialog | null>(null);
  /** Video yang sedang dipilihkan koleksinya / akan dihapus (dialog bersama). */
  collecting = $state<Video | null>(null);
  deleting = $state<Video | null>(null);
  /** Tinggi pemutar yang disimpan di menu kiri, supaya ruangnya di menu pas. */
  dockHeight = $state(0);
  /** Video yang detail berkasnya sedang ditampilkan. */
  inspecting = $state<Video | null>(null);
  subtitleJobs = $state<SubtitleJob[]>([]);
  update = $state<UpdateInfo | null>(null);
  updateChecking = $state(false);
  updateInstalling = $state(false);
  updateProgress = $state<UpdateProgress | null>(null);
  updateError = $state<string | null>(null);
  /** Status alat pengunduh (yt-dlp, ffmpeg, Deno) yang diunduh saat pertama dibuka. */
  tools = $state<ToolsStatus | null>(null);
  toolsProgress = $state<ToolsProgress | null>(null);
  toolsError = $state<string | null>(null);
  /** Dialog penyiapan alat ditutup pengguna (unduhan tetap jalan di latar). */
  toolsDialogHidden = $state(false);
  toasts = $state<Toast[]>([]);

  /** Antrean putar buatan pengguna ("Putar berikutnya" / "Tambah ke antrean"). */
  upNext = $state<Video[]>([]);
  /** Video yang sedang diganti namanya. */
  renaming = $state<Video | null>(null);
  /** Berkas yang menunggu konfirmasi impor (salin atau biarkan di tempat). */
  importPaths = $state<string[] | null>(null);
  importProgress = $state<ImportProgress | null>(null);
  /** Berkas sedang diseret dari Finder/Explorer ke jendela. */
  fileDragOver = $state(false);
  /** Video yang akan dikirim ke perangkat lain. */
  /** Dialog kirim ke perangkat lain: beberapa video, atau satu koleksi utuh. */
  sharing = $state<ShareTarget | null>(null);
  /** Dialog undang nonton bareng terbuka. */
  partyPicker = $state(false);
  peers = $state<Peer[]>([]);
  /** Keadaan fitur jaringan lokal; dipakai untuk menjelaskan kenapa perangkat lain tidak terlihat. */
  lan = $state<LanStatus | null>(null);
  transfers = $state<Record<string, TransferProgress>>({});
  party = $state<Party | null>(null);
  /** Jumlah video baru di semua langganan (untuk lencana di menu). */
  subscriptionNew = $state(0);
  /** Wi-Fi yang sedang dipakai dan apakah unduhan boleh berjalan di sana. */
  network = $state<NetStatus | null>(null);
  /** Tanya "tetap unduh?" setelah menambah unduhan di Wi-Fi bukan pilihan. */
  wifiPrompt = $state<{ ids: string[]; ssid: string | null } | null>(null);

  /** Folder video dan apakah isinya selamat saat aplikasi dicopot. */
  storage = $state<StorageLocation | null>(null);
  storageMove = $state<MoveProgress | null>(null);
  storageBusy = $state(false);
  /** Dialog "Simpan video di folder HP" (Android). */
  storageDialog = $state(false);
  /** Cadangan dari pemasangan sebelumnya, menunggu jawaban pengguna. */
  foundBackup = $state<FoundBackup | null>(null);

  activeDownloads = $derived(
    this.downloads.filter((j) => j.status === "running" || j.status === "processing" || j.status === "queued").length,
  );

  /** Jarak pesan melayang dari bawah layar di HP. Halaman tonton menutupi navbar, jadi navbar tidak dihitung. */
  floatingBottom = $derived((this.player && this.player.mode !== "dock" ? 0 : this.bottomHeight) + 12);

  private toastSeq = 0;

  toast(t: Omit<Toast, "id">, ttl = 4500) {
    const id = ++this.toastSeq;
    this.toasts.push({ ...t, id });
    if (ttl > 0) setTimeout(() => this.dismiss(id), ttl);
    return id;
  }

  dismiss(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  error(e: unknown, fallbackTitle?: string) {
    const err = toAppError(e);
    this.toast(
      { tone: "error", title: fallbackTitle ?? errorTitle(err), message: err.message, copy: errorReport(err) },
      10000,
    );
  }

  async init() {
    const [settings, downloads] = await Promise.all([api.getSettings(), api.listDownloads()]);
    this.settings = settings;
    this.downloads = downloads;
    this.applyTheme();
    await this.refreshMeta();

    await api.onJob((job) => {
      const i = this.downloads.findIndex((j) => j.id === job.id);
      const prev = i >= 0 ? this.downloads[i] : null;
      if (i >= 0) this.downloads[i] = job;
      else this.downloads.push(job);
      if (prev && prev.status !== job.status) {
        if (job.status === "completed") {
          this.toast({ tone: "success", title: "Unduhan selesai", message: job.title });
          if (job.warning) this.toast({ tone: "info", title: "Catatan", message: job.warning }, 8000);
        } else if (job.status === "failed" && job.error) {
          this.toast(
            { tone: "error", title: errorTitle(job.error), message: job.error.message, copy: errorReport(job.error, job) },
            10000,
          );
        }
      }
    });
    await api.onJobsRemoved((ids) => {
      this.downloads = this.downloads.filter((j) => !ids.includes(j.id));
    });
    await api.onLibraryChanged(() => this.bumpLibrary());
    await api.onSubtitlesChanged(() => this.refreshSubtitleJobs());
    await api.onToolsProgress((p) => {
      this.toolsProgress = p;
      if (p.error) this.toolsError = p.error;
    });
    await api.onUpdateProgress((p) => (this.updateProgress = p));
    this.tools = await api.toolsStatus().catch(() => null);
    this.network = await api.wifiStatus().catch(() => null);
    await api.onNetworkStatus((s) => {
      const before = this.network;
      this.network = s;
      const paused = this.downloads.filter((j) => j.status === "paused").length;
      if (before?.allowed && !s.allowed && paused) {
        this.toast(
          { tone: "info", title: "Unduhan dijeda", message: `Wi-Fi "${s.ssid ?? "ini"}" bukan pilihan. Lanjut sendiri di Wi-Fi pilihan, atau lanjutkan manual di halaman Unduh.` },
          8000,
        );
      }
    });
    if (this.tools && !this.tools.ready) this.installTools();
    this.refreshSubtitleJobs();
    this.checkUpdateQuietly();
    this.restoreUpNext();
    await this.initLan();
    await api.onImportProgress((p) => (this.importProgress = p.stage === "Selesai" ? null : p));
    await api.onFileDrop((e) => {
      if (e.kind === "over") this.fileDragOver = true;
      else if (e.kind === "leave") this.fileDragOver = false;
      else {
        this.fileDragOver = false;
        this.askImport(e.paths);
      }
    });
    await api.onSubscriptionsChanged(() => this.refreshSubscriptionBadge());
    this.refreshSubscriptionBadge();
    await this.initStorage();
    await this.initShared();
  }

  // ---------- Bagikan ke TontonanKu (Android) ----------

  /** Playlist yang dibagikan: dibuka di halaman Unduh supaya pengguna memilih isinya. */
  sharedPlaylist = $state<InspectResult | null>(null);

  private async initShared() {
    if (!isAndroid) return;
    const check = () => {
      if (document.visibilityState === "visible") void this.checkShared();
    };
    document.addEventListener("visibilitychange", check);
    window.addEventListener("focus", check);
    await this.checkShared();
  }

  private async checkShared() {
    const text = await api.takeShared().catch(() => "");
    if (!text) return;
    // Aplikasi lain sering membagikan "Judul video https://…".
    const url = text.match(/https?:\/\/[^\s<>"]+/)?.[0];
    if (!url) {
      this.toast({ tone: "info", title: "Tidak ada tautan di yang dibagikan", message: text.slice(0, 120) }, 6000);
      return;
    }
    await this.downloadShared(url);
  }

  /** Langsung diunduh dengan kualitas default; playlist ditanyakan dulu. */
  async downloadShared(url: string) {
    this.leaveWatch();
    this.route = "downloads";
    const loading = this.toast({ tone: "info", title: "Membaca tautan yang dibagikan…", message: url }, 0);
    try {
      // Alat pengunduh disiapkan sebentar saat aplikasi baru pertama kali dibuka.
      for (let i = 0; i < 120 && this.tools && !this.tools.ready && !this.toolsError; i++) await new Promise((r) => setTimeout(r, 500));
      const info = await api.inspectUrl(url);
      if (info.entries.length > 1) {
        this.sharedPlaylist = info;
        return;
      }
      const res = await api.addDownloads(info.entries, this.settings ? [this.settings.defaultQuality] : []);
      this.afterEnqueue(res);
      if (res.added.length) this.toast({ tone: "success", title: "Mulai diunduh", message: res.added[0].title });
      else this.toast({ tone: "info", title: "Sudah ada", message: `${info.entries[0]?.title ?? "Video ini"} sudah di galeri atau sedang diunduh.` });
    } catch (e) {
      this.error(e, "Tautan yang dibagikan gagal diunduh");
    } finally {
      this.dismiss(loading);
    }
  }

  // ---------- Penyimpanan aman dan cadangan ----------

  private async initStorage() {
    await api.onStorageMove((p) => {
      this.storageMove = p.done ? null : p;
      if (p.done && p.count > p.failed) this.toast({ tone: "success", title: `${p.count - p.failed} video dipindah ke folder Movies` });
      if (p.done && p.failed) this.toast({ tone: "error", title: `${p.failed} video belum bisa dipindah`, message: "Periksa ruang penyimpanan HP. Akan dicoba lagi saat aplikasi dibuka." }, 10000);
    });
    // Posisi tonton terakhir ikut tersimpan saat aplikasi ditinggalkan.
    document.addEventListener("visibilitychange", () => {
      if (document.visibilityState === "hidden") api.backupNow().catch(() => {});
    });
    try {
      this.storage = await api.useSafeStorage(false);
      await this.syncDownloadDir();
    } catch (e) {
      this.storage = await api.storageLocation().catch(() => null);
      this.error(e, "Folder video belum bisa dipindah");
    }
    if (this.storage && !this.storage.safe && localStorage.getItem("ttk.storageAsked") !== "1") this.storageDialog = true;
    await this.checkFoundBackup();
  }

  private async syncDownloadDir() {
    if (this.settings && this.storage && this.settings.downloadDir !== this.storage.dir) this.settings = await api.getSettings();
  }

  async checkFoundBackup() {
    this.foundBackup = await api.backupFound().catch(() => null);
  }

  /** Minta izin lalu pindahkan video ke Movies/TontonanKu. */
  async makeStorageSafe() {
    this.storageBusy = true;
    try {
      this.storage = await api.useSafeStorage(true);
      await this.syncDownloadDir();
      if (this.storage.safe) {
        this.storageDialog = false;
        this.toast({ tone: "success", title: "Video kini aman dari copot pasang", message: this.storage.dir });
        await this.checkFoundBackup();
      } else {
        this.toast({ tone: "info", title: "Izin belum diberikan", message: "Nyalakan izin akses semua berkas untuk TontonanKu, lalu kembali ke sini." }, 8000);
      }
    } catch (e) {
      this.error(e, "Folder video belum bisa dipindah");
    } finally {
      this.storageBusy = false;
      this.storageMove = null;
    }
  }

  postponeStorage() {
    this.storageDialog = false;
    localStorage.setItem("ttk.storageAsked", "1");
  }

  /** Pesan setelah pemulihan, termasuk tawaran mengunduh lagi video yang berkasnya tidak ada. */
  async afterRestore(r: RestoreResult) {
    this.settings = await api.getSettings();
    this.applyTheme();
    await this.refreshLan();
    if (this.settings.lanEnabled) void this.askLanPermission();
    this.bumpLibrary();
    this.refreshSubscriptionBadge();
    this.toast(
      {
        tone: "success",
        title: `${r.videos} video dan ${r.collections} koleksi dipulihkan`,
        message: r.missing ? `${r.missing} video lain tidak ada di perangkat ini. Favorit dan koleksinya kembali begitu videonya ada lagi.` : undefined,
        action: r.missing ? { label: "Lihat", run: () => (this.route = "settings") } : undefined,
      },
      r.missing ? 12000 : 5000,
    );
  }

  async refreshSubscriptionBadge() {
    try {
      const subs = await api.listSubscriptions();
      this.subscriptionNew = subs.reduce((n, s) => n + s.newCount, 0);
    } catch {
      /* abaikan */
    }
  }

  // ---------- Impor ----------

  /** Tampilkan dialog impor untuk berkas yang dipilih atau diseret. */
  askImport(paths: string[]) {
    const ok = paths.filter((p) => /\.[a-z0-9]+$/i.test(p));
    if (!ok.length) return;
    this.importPaths = ok;
  }

  async pickAndImport() {
    try {
      const paths = await api.pickMediaFiles();
      if (paths?.length) this.askImport(paths);
    } catch (e) {
      this.error(e);
    }
  }

  async runImport(paths: string[], copy: boolean) {
    this.importPaths = null;
    this.importProgress = { index: 0, count: paths.length, name: "", stage: "Memulai" };
    try {
      const res = await api.importFiles(paths, copy);
      this.importProgress = null;
      if (res.added.length) {
        this.toast({ tone: "success", title: `${res.added.length} berkas masuk galeri`, message: copy ? "Disalin ke folder TontonanKu." : "Berkas aslinya tetap di tempatnya." });
      }
      if (res.skipped.length) {
        this.toast({ tone: "info", title: `${res.skipped.length} berkas dilewati`, message: res.skipped.slice(0, 4).join("\n") }, 10000);
      }
      this.bumpLibrary();
    } catch (e) {
      this.importProgress = null;
      this.error(e, "Impor gagal");
    }
  }

  // ---------- Antrean putar ----------

  private saveUpNext() {
    localStorage.setItem("ttk.upNext", JSON.stringify(this.upNext.map((v) => v.id)));
  }

  private async restoreUpNext() {
    const ids = JSON.parse(localStorage.getItem("ttk.upNext") ?? "[]") as string[];
    if (!ids.length) return;
    try {
      const all = await api.listVideos({});
      const byId = new Map(all.map((v) => [v.id, v]));
      this.upNext = ids.map((id) => byId.get(id)).filter((v): v is Video => !!v);
    } catch {
      /* abaikan */
    }
  }

  /** Taruh di urutan pertama antrean. Bila belum ada yang diputar, langsung diputar. */
  playNextInQueue(video: Video) {
    if (!this.player) return this.play(video);
    this.upNext = [video, ...this.upNext.filter((v) => v.id !== video.id)];
    this.saveUpNext();
    this.toast({ tone: "success", title: "Diputar berikutnya", message: video.title }, 2500);
  }

  addToQueue(video: Video) {
    if (!this.player) return this.play(video);
    if (this.upNext.some((v) => v.id === video.id)) {
      this.toast({ tone: "info", title: "Sudah ada di antrean", message: video.title }, 2500);
      return;
    }
    this.upNext = [...this.upNext, video];
    this.saveUpNext();
    this.toast({ tone: "success", title: "Ditambahkan ke antrean", message: `${video.title} · urutan ${this.upNext.length}` }, 2500);
  }

  removeFromQueue(id: string) {
    this.upNext = this.upNext.filter((v) => v.id !== id);
    this.saveUpNext();
  }

  moveInQueue(id: string, delta: number) {
    const i = this.upNext.findIndex((v) => v.id === id);
    const j = i + delta;
    if (i < 0 || j < 0 || j >= this.upNext.length) return;
    const next = [...this.upNext];
    [next[i], next[j]] = [next[j], next[i]];
    this.upNext = next;
    this.saveUpNext();
  }

  clearQueue() {
    this.upNext = [];
    this.saveUpNext();
  }

  /** Ambil video pertama dari antrean (dipakai saat pindah ke video berikutnya). */
  shiftQueue(): Video | null {
    const [first, ...rest] = this.upNext;
    if (!first) return null;
    this.upNext = rest;
    this.saveUpNext();
    return first;
  }

  // ---------- Jaringan lokal ----------

  private async initLan() {
    await api.onPeers((p) => (this.peers = p));
    await api.onLanStatus((s) => this.applyLan(s));
    await this.refreshLan();
    // HP yang hanya menerima kiriman tidak pernah membuka daftar perangkat, jadi izinnya ditanyakan di sini.
    if (this.settings?.lanEnabled) void this.askLanPermission();
    await api.onOffer((o) => this.onOffer(o));
    await api.onTransfer((t) => this.onTransfer(t));
    await api.onPartyInvite((i) => this.onInvite(i));
    await api.onPartyMembers((names) => {
      if (this.party?.role !== "host") return;
      const joined = names.filter((n) => !this.party!.members.includes(n));
      const left = this.party.members.filter((n) => !names.includes(n));
      this.party.members = names;
      for (const n of joined) this.toast({ tone: "info", title: `${n} ikut nonton bareng` }, 3000);
      for (const n of left) this.toast({ tone: "info", title: `${n} keluar dari nonton bareng` }, 3000);
    });
  }

  private applyLan(s: LanStatus) {
    this.lan = s;
    this.peers = s.peers;
  }

  async refreshLan() {
    try {
      this.applyLan(await api.lanStatus());
    } catch {
      /* abaikan */
    }
  }

  /** Android 17+: tanpa izin ini perangkat lain tidak bisa ditemukan. Di sistem lain langsung selesai. */
  private askLanPermission() {
    return api.lanPermission(true).catch(() => false);
  }

  async setLan(on: boolean) {
    if (on) await this.askLanPermission();
    await this.saveSettings({ lanEnabled: on });
    await this.refreshLan();
  }

  private onOffer(o: OfferNotice) {
    const count = o.count ?? 1;
    const what = o.collection ? `koleksi "${o.collection}"` : count > 1 ? `${count} video` : "video";
    let note = "";
    if (o.already) note = count > 1 ? " · semuanya sudah ada di galerimu" : " · sudah ada di galerimu";
    else if (o.alreadyCount) note = ` · ${o.alreadyCount} sudah ada di galerimu`;
    const id = this.toast(
      {
        tone: "info",
        title: `${o.fromName} mengirim ${what}`,
        message: `${o.title} · ${formatBytes(o.size, 0)}${note}`,
        action: {
          label: "Terima",
          run: () => {
            this.dismiss(id);
            api.lanAcceptOffer(o.offerId).catch((e) => this.error(e, "Kiriman gagal diterima"));
            this.transfers[o.offerId] = {
              offerId: o.offerId,
              title: o.title,
              received: 0,
              total: o.size,
              done: false,
              error: null,
              videoId: null,
              index: 0,
              count,
              current: "",
              receivedCount: 0,
              failedCount: 0,
              collectionId: null,
            };
          },
        },
      },
      0,
    );
  }

  private onTransfer(t: TransferProgress) {
    if (!t.done) {
      this.transfers[t.offerId] = t;
      return;
    }
    delete this.transfers[t.offerId];
    if (t.error) {
      this.toast({ tone: "error", title: "Kiriman gagal", message: `${t.title}: ${t.error}` }, 10000);
      return;
    }
    const many = (t.count ?? 1) > 1;
    const failed = t.failedCount ? ` ${t.failedCount} video gagal diterima.` : "";
    const collectionId = t.collectionId;
    this.toast(
      {
        tone: t.failedCount ? "info" : "success",
        title: many ? `${t.receivedCount} video diterima` : "Kiriman diterima",
        message: `${t.title}${failed ? ` ·${failed}` : ""}`,
        action: collectionId != null ? { label: "Buka koleksi", run: () => this.openCollection(collectionId) } : undefined,
      },
      failed ? 10000 : undefined,
    );
    if (collectionId != null) void this.refreshMeta();
    this.bumpLibrary();
  }

  private onInvite(i: InviteNotice) {
    const id = this.toast(
      {
        tone: "info",
        title: `${i.hostName} mengajak nonton bareng`,
        message: i.title,
        action: {
          label: "Gabung",
          run: async () => {
            this.dismiss(id);
            try {
              await api.partyJoin(i.partyId);
              this.party = { role: "member", partyId: i.partyId, hostName: i.hostName, members: [] };
            } catch (e) {
              this.error(e, "Tidak bisa bergabung");
            }
          },
        },
      },
      60000,
    );
  }

  async startParty(peerIds: string[]) {
    const p = this.player;
    if (!p) return;
    try {
      const el = sharedVideo();
      const info = await api.partyStart(p.video.id, peerIds, el.currentTime || 0, el.paused);
      if (!this.party) this.party = { role: "host", partyId: info.partyId, hostName: this.settings?.deviceName ?? "", members: info.members };
      if (info.failed.length) {
        this.toast({ tone: "error", title: "Sebagian perangkat tidak menjawab", message: info.failed.join(", ") }, 8000);
      } else {
        this.toast({ tone: "success", title: "Undangan terkirim", message: "Pemutaran akan serempak saat mereka bergabung." });
      }
    } catch (e) {
      this.error(e, "Nonton bareng gagal dimulai");
    }
  }

  async endParty() {
    const p = this.party;
    if (!p) return;
    this.party = null;
    if (p.role === "host") await api.partyEnd().catch(() => {});
    else await api.partyLeave().catch(() => {});
  }

  /** Mengunduh alat yang belum ada (atau semuanya bila `force`). */
  async installTools(force = false) {
    this.toolsError = null;
    this.toolsProgress = null;
    if (this.tools) this.tools = { ...this.tools, installing: true };
    try {
      this.tools = await api.installTools(force);
      if (this.tools.ready) this.toast({ tone: "success", title: "Alat pengunduh siap", message: "Sekarang kamu bisa mengunduh video." });
    } catch (e) {
      this.toolsError = toAppError(e).message;
      this.tools = await api.toolsStatus().catch(() => this.tools);
    }
  }

  async refreshSubtitleJobs() {
    try {
      this.subtitleJobs = await api.listSubtitleJobs();
    } catch {
      /* abaikan */
    }
  }

  /** Cek pembaruan setiap aplikasi dibuka, tanpa mengganggu bila gagal (mis. offline). */
  async checkUpdateQuietly() {
    try {
      const info = await this.checkUpdate();
      if (info.available && localStorage.getItem("ttk.updateDismissed") !== info.latest) {
        this.toast(
          {
            tone: "info",
            title: `TontonanKu ${info.latest} tersedia`,
            message: `Versi kamu ${info.current}. ${this.narrow ? "Tombol Perbarui ada di menu Lainnya." : "Tombol Perbarui ada di bawah menu kiri."}`,
            action: { label: "Lihat", run: () => (this.route = "settings") },
          },
          12000,
        );
      }
    } catch {
      /* offline atau belum ada rilis: diam saja */
    }
  }

  /** Memeriksa rilis terbaru di GitHub. Melempar error bila gagal. */
  async checkUpdate(): Promise<UpdateInfo> {
    this.updateChecking = true;
    this.updateError = null;
    try {
      const info = await api.checkAppUpdate();
      this.update = info;
      return info;
    } catch (e) {
      this.updateError = toAppError(e).message;
      throw e;
    } finally {
      this.updateChecking = false;
    }
  }

  /** Mengunduh dan memasang versi baru, lalu aplikasi dibuka ulang. */
  async installUpdate() {
    if (this.updateInstalling) return;
    this.updateInstalling = true;
    this.updateError = null;
    this.updateProgress = null;
    try {
      await api.installAppUpdate();
      if (isAndroid) {
        // Pemasang Android terbuka; pengguna bisa saja membatalkannya di sana.
        this.updateInstalling = false;
        this.updateProgress = null;
        this.toast({ tone: "info", title: "Tekan Update di jendela Android", message: "Setelah selesai, buka lagi TontonanKu." }, 10000);
        return;
      }
      this.updateProgress = { downloaded: 0, total: null, stage: "Memasang dan membuka ulang aplikasi…" };
    } catch (e) {
      this.updateError = toAppError(e).message;
      this.updateInstalling = false;
      this.error(e, "Pembaruan gagal");
    }
  }

  async refreshMeta() {
    const [collections, channels] = await Promise.all([api.listCollections(), api.listChannels()]);
    this.collections = collections;
    this.channels = channels;
  }

  /** Dipanggil setelah menambah unduhan: tanya dulu bila langsung dijeda karena Wi-Fi. */
  afterEnqueue(res: EnqueueResult) {
    if (isAndroid && res.added.length && localStorage.getItem("ttk.notifAsked") !== "1") {
      // Sekali saja: izin menampilkan progres unduhan di notifikasi.
      localStorage.setItem("ttk.notifAsked", "1");
      api.askNotifications().catch(() => {});
    }
    if (!res.paused) return;
    const ids = res.added.map((j) => j.id);
    this.wifiPrompt = { ids, ssid: res.network?.ssid ?? null };
  }

  async resumeDownloads(ids: string[]) {
    try {
      await api.resumeDownloads(ids);
    } catch (e) {
      this.error(e, "Gagal melanjutkan unduhan");
    }
  }

  bumpLibrary() {
    this.libraryVersion++;
    this.refreshMeta().catch(() => {});
  }

  applyTheme() {
    const dark = (this.settings?.theme ?? "dark") === "dark";
    document.documentElement.classList.toggle("dark", dark);
  }

  async saveSettings(patch: Partial<Settings>) {
    if (!this.settings) return;
    const next = { ...this.settings, ...patch };
    this.settings = next; // optimis
    this.applyTheme();
    try {
      this.settings = await api.updateSettings(next);
      this.applyTheme();
    } catch (e) {
      this.error(e, "Pengaturan gagal disimpan");
      this.settings = await api.getSettings();
      this.applyTheme();
    }
  }

  async toggleFavorite(video: Video) {
    const next = !video.favorite;
    video.favorite = next;
    try {
      await api.setFavorite(video.id, next);
      if (this.filter.favoritesOnly) this.libraryVersion++;
    } catch (e) {
      video.favorite = !next;
      this.error(e);
    }
  }

  play(video: Video, queue: Video[] = [], opts: { resume?: boolean } = {}) {
    // Anggota nonton bareng mengikuti tuan rumah; memilih video lain berarti keluar.
    if (this.party?.role === "member" && this.player?.video.id !== video.id) {
      this.toast({ tone: "info", title: "Keluar dari nonton bareng", message: `Kamu memutar video lain.` }, 3000);
      this.endParty();
    }
    if (this.player && this.player.video.id === video.id) {
      this.player.mode = "watch";
      return;
    }
    this.player = { video, queue, mode: "watch", resume: opts.resume };
  }

  /** Perkecil pemutar ke menu kiri bagian bawah; video/musik tetap berputar. */
  minimizePlayer() {
    if (this.player) this.player.mode = "dock";
  }

  /** Buka lagi halaman tonton. */
  expandPlayer() {
    if (this.player) this.player.mode = "watch";
  }

  /** Dipanggil saat pindah menu: halaman tonton diperkecil supaya halaman tujuan terlihat. */
  leaveWatch() {
    if (this.player && (this.player.mode === "watch" || this.player.mode === "full")) this.player.mode = "dock";
  }

  setRepeatAll(on: boolean) {
    this.repeatAll = on;
    localStorage.setItem("ttk.repeatAll", on ? "1" : "0");
    if (on && this.repeatOne) this.setRepeatOne(false);
  }

  setRepeatOne(on: boolean) {
    this.repeatOne = on;
    localStorage.setItem("ttk.repeatOne", on ? "1" : "0");
    if (on && this.repeatAll) this.setRepeatAll(false);
  }

  /** Buka menu klik kanan di posisi kursor. */
  openContextMenu(e: MouseEvent, items: MenuItem[]) {
    e.preventDefault();
    e.stopPropagation();
    if (!items.length) return;
    this.menu = { items, x: e.clientX, y: e.clientY };
  }

  /** Buka menu yang menempel pada tombol (mis. titik tiga). Klik lagi pada tombol yang sama menutupnya. */
  openMenuAt(button: HTMLElement, key: string, items: MenuItem[]) {
    if (this.menu?.key === key) {
      this.menu = null;
      return;
    }
    // Tombol ini baru saja menutup menunya lewat "klik di luar": jangan langsung dibuka lagi.
    if (this.menuClosed.key === key && performance.now() - this.menuClosed.at < 400) return;
    const r = button.getBoundingClientRect();
    this.menu = { items, x: r.right, y: r.bottom, anchor: r, key };
  }

  closeMenu(byOutsideClick = false) {
    if (byOutsideClick && this.menu) this.menuClosed = { key: this.menu.key, at: performance.now() };
    this.menu = null;
  }

  /** Putar semua video di koleksi (beserta subkoleksinya) dari awal. */
  async playCollection(c: Collection) {
    try {
      const videos = await api.listVideos({ search: "", channel: null, favoritesOnly: false, collectionId: c.id, sort: "manual" });
      if (!videos.length) {
        this.toast({ tone: "info", title: "Koleksi ini masih kosong" });
        return;
      }
      this.play(videos[0], videos);
    } catch (e) {
      this.error(e);
    }
  }

  /** Kirim koleksi utuh (beserta subkoleksi) ke perangkat lain. */
  async shareCollection(c: Collection) {
    try {
      const videos = await api.listVideos({ search: "", channel: null, favoritesOnly: false, collectionId: c.id, sort: "manual" });
      if (!videos.length) {
        this.toast({ tone: "info", title: "Koleksi ini masih kosong" });
        return;
      }
      this.sharing = { videos, collection: c };
    } catch (e) {
      this.error(e);
    }
  }

  stopPlayer() {
    if (this.party?.role === "member") this.endParty();
    this.player = null;
    this.libraryVersion++;
  }

  /** Pindah halaman dari menu kiri atau navbar bawah. Galeri selalu dibuka tanpa filter koleksi/Favorit. */
  go(route: Route) {
    this.leaveWatch();
    if (route === "gallery") this.filter = { ...this.filter, favoritesOnly: false, collectionId: null };
    this.route = route;
  }

  showFavorites() {
    this.leaveWatch();
    this.filter = { ...this.filter, favoritesOnly: true, collectionId: null };
    this.route = "gallery";
  }

  openCollection(id: number | null) {
    this.leaveWatch();
    this.filter = { ...this.filter, collectionId: id, favoritesOnly: false, channel: null };
    this.route = "gallery";
  }
}

export const store = new AppStore();
