// State global aplikasi memakai rune Svelte 5.
import { api } from "./api";
import { errorReport } from "./clipboard";
import { errorTitle, toAppError } from "./format";
import type { Collection, DownloadJob, Settings, SortBy, SubtitleJob, ToolsProgress, ToolsStatus, UpdateInfo, Video } from "./types";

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
  player = $state<{ video: Video; queue: Video[]; mode: "full" | "mini" } | null>(null);
  /** Video yang detail berkasnya sedang ditampilkan. */
  inspecting = $state<Video | null>(null);
  subtitleJobs = $state<SubtitleJob[]>([]);
  update = $state<UpdateInfo | null>(null);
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

  /** Cek pembaruan sekali sehari saat aplikasi dibuka, tanpa mengganggu bila gagal. */
  async checkUpdateQuietly() {
    const last = Number(localStorage.getItem("ttk.updateCheckedAt") ?? 0);
    if (Date.now() - last < 20 * 3600 * 1000) return;
    try {
      const info = await api.checkAppUpdate();
      localStorage.setItem("ttk.updateCheckedAt", String(Date.now()));
      this.update = info;
      if (info.available && localStorage.getItem("ttk.updateDismissed") !== info.latest) {
        this.toast(
          {
            tone: "info",
            title: `TontonanKu ${info.latest} tersedia`,
            message: `Versi kamu ${info.current}. Buka Pengaturan untuk memperbarui.`,
            action: { label: "Lihat", run: () => (this.route = "settings") },
          },
          12000,
        );
      }
    } catch {
      /* offline atau belum ada rilis: diam saja */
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

  play(video: Video, queue: Video[] = []) {
    if (this.player && this.player.video.id === video.id) {
      this.player.mode = "full";
      return;
    }
    this.player = { video, queue, mode: "full" };
  }

  /** Perkecil pemutar; video/musik tetap berputar di latar belakang. */
  minimizePlayer() {
    if (this.player) this.player.mode = "mini";
  }

  expandPlayer() {
    if (this.player) this.player.mode = "full";
  }

  stopPlayer() {
    this.player = null;
    this.libraryVersion++;
  }

  openCollection(id: number | null) {
    this.filter = { ...this.filter, collectionId: id, favoritesOnly: false, channel: null };
    this.route = "gallery";
  }
}

export const store = new AppStore();
