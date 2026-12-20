// Lapisan tipis di atas `invoke`. Di luar Tauri (mis. `npm run dev` di browser)
// otomatis memakai backend tiruan supaya UI tetap bisa dikembangkan & difoto.
import type {
  Collection,
  DownloadJob,
  EnqueueResult,
  Entry,
  InspectResult,
  Inspection,
  Quality,
  Settings,
  Subtitle,
  SubtitleJob,
  SubtitleOption,
  ToolInfo,
  ToolsProgress,
  ToolsStatus,
  UpdateInfo,
  UpdateProgress,
  Video,
  VideoQuery,
} from "./types";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type Unlisten = () => void;

export interface Backend {
  inspectUrl(url: string): Promise<InspectResult>;
  /** Satu pekerjaan dibuat untuk setiap kualitas di `qualities`. */
  addDownloads(entries: Entry[], qualities: Quality[]): Promise<EnqueueResult>;
  cancelAllDownloads(): Promise<number>;
  listDownloads(): Promise<DownloadJob[]>;
  cancelDownload(id: string): Promise<void>;
  retryDownload(id: string): Promise<void>;
  clearFinishedDownloads(): Promise<void>;
  listVideos(query: VideoQuery): Promise<Video[]>;
  getVideo(id: string): Promise<Video>;
  listChannels(): Promise<string[]>;
  setFavorite(id: string, favorite: boolean): Promise<void>;
  savePosition(id: string, position: number): Promise<void>;
  deleteVideo(id: string, deleteFiles: boolean): Promise<void>;
  deleteVideoFile(id: string, label: string): Promise<void>;
  availableHeights(id: string): Promise<number[]>;
  inspectVideo(id: string): Promise<Inspection>;
  revealFile(id: string, path: string): Promise<void>;
  subtitleOptions(id: string): Promise<SubtitleOption[]>;
  downloadSubtitles(id: string, langs: string): Promise<Subtitle[]>;
  listSubtitleJobs(): Promise<SubtitleJob[]>;
  retrySubtitleJob(id: string, langs: string): Promise<void>;
  removeSubtitleJob(id: string, langs: string): Promise<void>;
  toolsStatus(): Promise<ToolsStatus>;
  installTools(force?: boolean): Promise<ToolsStatus>;
  checkAppUpdate(): Promise<UpdateInfo>;
  installAppUpdate(): Promise<void>;
  openReleasePage(): Promise<void>;
  listCollections(): Promise<Collection[]>;
  createCollection(name: string, parentId?: number | null): Promise<number>;
  moveCollection(id: number, parentId: number | null): Promise<void>;
  renameCollection(id: number, name: string): Promise<void>;
  deleteCollection(id: number): Promise<void>;
  setInCollection(collectionId: number, videoId: string, present: boolean): Promise<void>;
  /** Simpan urutan manual galeri (boleh sebagian, mis. hasil filter Favorit). */
  reorderVideos(ids: string[]): Promise<void>;
  /** Simpan urutan manual sebuah koleksi. */
  reorderCollection(collectionId: number, ids: string[]): Promise<void>;
  getSettings(): Promise<Settings>;
  updateSettings(settings: Settings): Promise<Settings>;
  toolInfo(): Promise<ToolInfo>;
  updateYtdlp(): Promise<string>;
  pickFolder(current: string): Promise<string | null>;
  setFullscreen(on: boolean): Promise<void>;
  isFullscreen(): Promise<boolean>;
  fileSrc(path: string | null | undefined): string | undefined;
  onJob(cb: (job: DownloadJob) => void): Promise<Unlisten>;
  onJobsRemoved(cb: (ids: string[]) => void): Promise<Unlisten>;
  onLibraryChanged(cb: () => void): Promise<Unlisten>;
  onSubtitlesChanged(cb: () => void): Promise<Unlisten>;
  onUpdateProgress(cb: (p: UpdateProgress) => void): Promise<Unlisten>;
  onToolsProgress(cb: (p: ToolsProgress) => void): Promise<Unlisten>;
}

async function createTauriBackend(): Promise<Backend> {
  const { invoke, convertFileSrc } = await import("@tauri-apps/api/core");
  const { listen } = await import("@tauri-apps/api/event");
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const dialog = await import("@tauri-apps/plugin-dialog");

  return {
    inspectUrl: (url) => invoke("inspect_url", { url }),
    addDownloads: (entries, qualities) => invoke("add_downloads", { entries, qualities }),
    cancelAllDownloads: () => invoke("cancel_all_downloads"),
    listDownloads: () => invoke("list_downloads"),
    cancelDownload: (id) => invoke("cancel_download", { id }),
    retryDownload: (id) => invoke("retry_download", { id }),
    clearFinishedDownloads: () => invoke("clear_finished_downloads"),
    listVideos: (query) => invoke("list_videos", { query }),
    getVideo: (id) => invoke("get_video", { id }),
    listChannels: () => invoke("list_channels"),
    setFavorite: (id, favorite) => invoke("set_favorite", { id, favorite }),
    savePosition: (id, position) => invoke("save_position", { id, position }),
    deleteVideo: (id, deleteFiles) => invoke("delete_video", { id, deleteFiles }),
    deleteVideoFile: (id, label) => invoke("delete_video_file", { id, label }),
    availableHeights: (id) => invoke("available_heights", { id }),
    inspectVideo: (id) => invoke("inspect_video", { id }),
    revealFile: (id, path) => invoke("reveal_file", { id, path }),
    subtitleOptions: (id) => invoke("subtitle_options", { id }),
    downloadSubtitles: (id, langs) => invoke("download_subtitles", { id, langs }),
    listSubtitleJobs: () => invoke("list_subtitle_jobs"),
    retrySubtitleJob: (id, langs) => invoke("retry_subtitle_job", { id, langs }),
    removeSubtitleJob: (id, langs) => invoke("remove_subtitle_job", { id, langs }),
    toolsStatus: () => invoke("tools_status"),
    installTools: (force) => invoke("install_tools", { force: force ?? false }),
    checkAppUpdate: () => invoke("check_app_update"),
    installAppUpdate: () => invoke("install_app_update"),
    openReleasePage: () => invoke("open_release_page"),
    listCollections: () => invoke("list_collections"),
    createCollection: (name, parentId) => invoke("create_collection", { name, parentId: parentId ?? null }),
    moveCollection: (id, parentId) => invoke("move_collection", { id, parentId }),
    renameCollection: (id, name) => invoke("rename_collection", { id, name }),
    deleteCollection: (id) => invoke("delete_collection", { id }),
    reorderVideos: (ids) => invoke("reorder_videos", { ids }),
    reorderCollection: (collectionId, ids) => invoke("reorder_collection", { collectionId, ids }),
    setInCollection: (collectionId, videoId, present) =>
      invoke("set_in_collection", { collectionId, videoId, present }),
    getSettings: () => invoke("get_settings"),
    updateSettings: (settings) => invoke("update_settings", { settings }),
    toolInfo: () => invoke("tool_info"),
    updateYtdlp: () => invoke("update_ytdlp"),
    pickFolder: async (current) => {
      const res = await dialog.open({ directory: true, defaultPath: current, title: "Pilih folder penyimpanan" });
      return typeof res === "string" ? res : null;
    },
    setFullscreen: (on) => getCurrentWindow().setFullscreen(on),
    isFullscreen: () => getCurrentWindow().isFullscreen(),
    fileSrc: (path) => (path ? convertFileSrc(path) : undefined),
    onJob: (cb) => listen<DownloadJob>("download://job", (e) => cb(e.payload)),
    onJobsRemoved: (cb) => listen<string[]>("download://removed", (e) => cb(e.payload)),
    onLibraryChanged: (cb) => listen("library://changed", () => cb()),
    onSubtitlesChanged: (cb) => listen("subtitles://changed", () => cb()),
    onUpdateProgress: (cb) => listen<UpdateProgress>("update://progress", (e) => cb(e.payload)),
    onToolsProgress: (cb) => listen<ToolsProgress>("tools://progress", (e) => cb(e.payload)),
  };
}

let backendPromise: Promise<Backend> | null = null;

export function backend(): Promise<Backend> {
  backendPromise ??= isTauri
    ? createTauriBackend()
    : import("./mock").then((m) => m.createMockBackend());
  return backendPromise;
}

/** Diisi sekali saat aplikasi dimulai, supaya komponen bisa memanggil api secara sinkron. */
export let api: Backend;

export async function initApi(): Promise<Backend> {
  api = await backend();
  return api;
}
