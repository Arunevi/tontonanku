// State global aplikasi memakai rune Svelte 5.
import { api } from "./api";
import { errorReport } from "./clipboard";
import { errorTitle, toAppError } from "./format";
import type { Collection, DownloadJob, Settings, SortBy, SubtitleJob, ToolsProgress, ToolsStatus, UpdateInfo, UpdateProgress, Video } from "./types";

/**
 * - `watch`: halaman tonton (video + daftar video lain), menu kiri tetap terlihat.
 * - `full`: layar penuh.
 * - `dock`: diperkecil ke menu kiri bagian bawah, tetap berputar.
 */
export type PlayerMode = "watch" | "full" | "dock";

export type Route = "gallery" | "downloads" | "collections" | "settings";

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

class AppStore {
  route = $state<Route>("gallery");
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

  activeDownloads = $derived(
    this.downloads.filter((j) => j.status === "running" || j.status === "processing" || j.status === "queued").length,
  );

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
    if (this.tools && !this.tools.ready) this.installTools();
    this.refreshSubtitleJobs();
    this.checkUpdateQuietly();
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
            message: `Versi kamu ${info.current}. Tombol Perbarui ada di bawah menu kiri.`,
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
  }

  stopPlayer() {
    this.player = null;
    this.libraryVersion++;
  }

  openCollection(id: number | null) {
    this.leaveWatch();
    this.filter = { ...this.filter, collectionId: id, favoritesOnly: false, channel: null };
    this.route = "gallery";
  }
}

export const store = new AppStore();
