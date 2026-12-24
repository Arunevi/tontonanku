// Lapisan tipis di atas `invoke`. Di luar Tauri (mis. `npm run dev` di browser)
// otomatis memakai backend tiruan supaya UI tetap bisa dikembangkan & difoto.
import type {
  HostInfo,
  ImportProgress,
  ConvertProgress,
  NetStatus,
  WifiInfo,
  StorageLocation,
  MoveProgress,
  FoundBackup,
  RestoreResult,
  MissingInfo,
  Marks,
  ImportResult,
  InviteNotice,
  LanStatus,
  OfferNotice,
  ShareResult,
  PartyControl,
  PartyState,
  Peer,
  PlayerState,
  StorageOverview,
  Subscription,
  SubscriptionItem,
  TransferProgress,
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
/** Aplikasi berjalan di Android (beberapa fitur desktop disembunyikan). */
export const isAndroid = typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent);

type Unlisten = () => void;

export interface Backend {
  inspectUrl(url: string): Promise<InspectResult>;
  /** Satu pekerjaan dibuat untuk setiap kualitas di `qualities`. */
  addDownloads(entries: Entry[], qualities: Quality[]): Promise<EnqueueResult>;
  cancelAllDownloads(): Promise<number>;
  listDownloads(): Promise<DownloadJob[]>;
  cancelDownload(id: string): Promise<void>;
  retryDownload(id: string): Promise<void>;
  /** Lanjutkan unduhan yang dijeda walau Wi-Fi bukan pilihan (kosong = semua). */
  resumeDownloads(ids: string[]): Promise<number>;
  wifiInfo(): Promise<WifiInfo>;
  wifiStatus(): Promise<NetStatus>;
  wifiRequestPermission(): Promise<void>;
  onNetworkStatus(cb: (s: NetStatus) => void): Promise<Unlisten>;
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

  /** Isi teks clipboard, dibaca lewat sistem (tanpa konfirmasi "Paste" dari WebView). */
  readClipboard(): Promise<string>;

  /** Teks yang dibagikan dari aplikasi lain (Android), atau kosong. Hanya diberikan sekali. */
  takeShared(): Promise<string>;
  /** Minta izin notifikasi progres unduhan (Android 13+). */
  askNotifications(): Promise<void>;
  /** Keadaan pemutar untuk layar kunci, notifikasi media, dan PiP Android. `true` bila HP punya PiP. */
  playerState(state: PlayerState): Promise<boolean>;
  /** Mengecilkan aplikasi menjadi jendela PiP (Android). */
  enterPip(): Promise<void>;

  /** Bab dan bagian sponsor yang sudah tersimpan. */
  videoMarks(id: string): Promise<Marks>;
  /** Sama, tetapi SponsorBlock diperiksa dulu bila sudah waktunya. */
  refreshVideoMarks(id: string): Promise<Marks>;

  // Penyimpanan aman (Android) dan cadangan
  storageLocation(): Promise<StorageLocation>;
  /** Pindah ke Movies/TontonanKu. `ask` = minta izin bila belum ada. */
  useSafeStorage(ask: boolean): Promise<StorageLocation>;
  onStorageMove(cb: (p: MoveProgress) => void): Promise<Unlisten>;
  backupNow(): Promise<boolean>;
  backupFound(): Promise<FoundBackup | null>;
  backupRestoreFound(): Promise<RestoreResult>;
  backupDismissFound(): Promise<void>;
  /** Simpan cadangan ke tempat pilihan pengguna. `false` bila dibatalkan. */
  backupExport(): Promise<boolean>;
  /** Pulihkan dari berkas pilihan pengguna. `null` bila dibatalkan. */
  backupImport(): Promise<RestoreResult | null>;
  backupMissing(): Promise<MissingInfo>;
  backupDownloadMissing(): Promise<number>;
  backupForgetMissing(): Promise<void>;

  // Ganti nama, impor, penyimpanan
  renameVideo(id: string, title: string, renameFiles: boolean): Promise<Video>;
  /** Pilih berkas video/audio dari komputer (null bila dibatalkan). */
  pickMediaFiles(): Promise<string[] | null>;
  importFiles(paths: string[], copy: boolean): Promise<ImportResult>;
  storageOverview(): Promise<StorageOverview>;
  deleteOrphanFiles(paths: string[]): Promise<number>;
  onImportProgress(cb: (p: ImportProgress) => void): Promise<Unlisten>;
  /** Ubah berkas yang tidak bisa diputar (MKV, AVI, …) menjadi MP4. */
  convertVideo(id: string, filePath: string): Promise<Video>;
  onConvertProgress(cb: (p: ConvertProgress) => void): Promise<Unlisten>;
  /** Berkas yang diseret dari Finder/Explorer ke jendela aplikasi. */
  onFileDrop(cb: (e: { kind: "over" | "drop" | "leave"; paths: string[] }) => void): Promise<Unlisten>;

  // Langganan
  listSubscriptions(): Promise<Subscription[]>;
  addSubscription(url: string, quality: string, autoDownload: boolean, backfill: number): Promise<Subscription>;
  updateSubscription(id: number, quality: string, autoDownload: boolean): Promise<void>;
  deleteSubscription(id: number): Promise<void>;
  checkSubscriptions(id?: number): Promise<number>;
  subscriptionItems(id: number): Promise<SubscriptionItem[]>;
  downloadSubscriptionItem(id: number, videoId: string): Promise<void>;
  skipSubscriptionItem(id: number, videoId: string): Promise<void>;
  onSubscriptionsChanged(cb: () => void): Promise<Unlisten>;

  // Jaringan lokal
  lanStatus(): Promise<LanStatus>;
  /** Sapa semua alamat di jaringan sekali lagi. */
  lanSearch(): Promise<void>;
  /** Izin jaringan lokal (Android 17+). `ask` menampilkan pertanyaannya bila belum diizinkan. */
  lanPermission(ask: boolean): Promise<boolean>;
  /** Buka pengaturan sistem tempat izin jaringan lokal diatur. */
  lanOpenSettings(): Promise<void>;
  /** Kirim beberapa video, atau satu koleksi utuh (`collectionId`). */
  lanShare(peerId: string, videoIds: string[], collectionId?: number | null): Promise<ShareResult>;
  lanAcceptOffer(offerId: string): Promise<void>;
  lanDeclineOffer(offerId: string): Promise<void>;
  partyStart(videoId: string, peerIds: string[], position: number, paused: boolean): Promise<HostInfo>;
  partyUpdate(videoId: string, position: number, paused: boolean, rate: number): Promise<void>;
  partyEnd(): Promise<void>;
  partyJoin(partyId: string): Promise<void>;
  partyPoll(): Promise<PartyState | null>;
  partyControl(action: "play" | "pause" | "seek", position: number): Promise<void>;
  partyLeave(): Promise<void>;
  onPeers(cb: (peers: Peer[]) => void): Promise<Unlisten>;
  onLanStatus(cb: (s: LanStatus) => void): Promise<Unlisten>;
  onOffer(cb: (o: OfferNotice) => void): Promise<Unlisten>;
  onTransfer(cb: (t: TransferProgress) => void): Promise<Unlisten>;
  onPartyInvite(cb: (i: InviteNotice) => void): Promise<Unlisten>;
  onPartyControl(cb: (c: PartyControl) => void): Promise<Unlisten>;
  onPartyMembers(cb: (names: string[]) => void): Promise<Unlisten>;
}

/** Wadah yang harus diubah ke MP4 dulu agar bisa diputar (sama dengan `media.rs`). */
export const CONVERT_EXTENSIONS = [
  "mkv", "avi", "wmv", "flv", "ts", "m2ts", "mts", "mpg", "mpeg", "vob", "ogv", "asf", "divx", "3gp", "wma", "ogg",
];

export const MEDIA_EXTENSIONS = [
  "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "flv", "mpg", "mpeg", "ts", "m2ts", "mts", "vob", "3gp", "ogv",
  "mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "wma",
];

async function createTauriBackend(): Promise<Backend> {
  const { invoke, convertFileSrc } = await import("@tauri-apps/api/core");
  const { listen } = await import("@tauri-apps/api/event");
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  const dialog = await import("@tauri-apps/plugin-dialog");

  return {
    inspectUrl: (url) => invoke("inspect_url", { url }),
    addDownloads: (entries, qualities) => invoke("add_downloads", { entries, qualities }),
    cancelAllDownloads: () => invoke("cancel_all_downloads"),
    listDownloads: () => invoke("list_downloads"),
    cancelDownload: (id) => invoke("cancel_download", { id }),
    retryDownload: (id) => invoke("retry_download", { id }),
    resumeDownloads: (ids) => invoke("resume_downloads", { ids }),
    wifiInfo: () => invoke("wifi_info"),
    wifiStatus: () => invoke("wifi_status"),
    wifiRequestPermission: () => invoke("wifi_request_permission"),
    onNetworkStatus: (cb) => listen<NetStatus>("network://status", (e) => cb(e.payload)),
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
    // Alamat http:// dipakai saat nonton bareng memutar langsung dari perangkat lain.
    fileSrc: (path) => (path ? (path.startsWith("http://") ? path : convertFileSrc(path)) : undefined),
    onJob: (cb) => listen<DownloadJob>("download://job", (e) => cb(e.payload)),
    onJobsRemoved: (cb) => listen<string[]>("download://removed", (e) => cb(e.payload)),
    onLibraryChanged: (cb) => listen("library://changed", () => cb()),
    onSubtitlesChanged: (cb) => listen("subtitles://changed", () => cb()),
    onUpdateProgress: (cb) => listen<UpdateProgress>("update://progress", (e) => cb(e.payload)),
    onToolsProgress: (cb) => listen<ToolsProgress>("tools://progress", (e) => cb(e.payload)),

    readClipboard: () => invoke("read_clipboard"),
    takeShared: () => invoke("take_shared"),
    askNotifications: () => invoke("ask_notifications"),
    playerState: (state) => invoke("player_state", { state }),
    enterPip: () => invoke("enter_pip"),
    videoMarks: (id) => invoke("video_marks", { id }),
    refreshVideoMarks: (id) => invoke("refresh_video_marks", { id }),
    storageLocation: () => invoke("storage_location"),
    useSafeStorage: (ask) => invoke("use_safe_storage", { ask }),
    onStorageMove: (cb) => listen<MoveProgress>("storage://move", (e) => cb(e.payload)),
    backupNow: () => invoke("backup_now"),
    backupFound: () => invoke("backup_found"),
    backupRestoreFound: () => invoke("backup_restore_found"),
    backupDismissFound: () => invoke("backup_dismiss_found"),
    backupExport: async () => {
      const name = `tontonanku-cadangan-${new Date().toISOString().slice(0, 10)}.json`;
      // Di Android pemilih tempatnya dibuka dari sisi aplikasi.
      const path = isAndroid
        ? null
        : await dialog.save({ title: "Simpan cadangan", defaultPath: name, filters: [{ name: "Cadangan TontonanKu", extensions: ["json"] }] });
      if (!isAndroid && !path) return false;
      return invoke("backup_export", { path, name });
    },
    backupImport: async () => {
      const path = isAndroid
        ? null
        : await dialog.open({ title: "Pilih cadangan", filters: [{ name: "Cadangan TontonanKu", extensions: ["json"] }] });
      if (!isAndroid && typeof path !== "string") return null;
      return invoke("backup_import", { path });
    },
    backupMissing: () => invoke("backup_missing"),
    backupDownloadMissing: () => invoke("backup_download_missing"),
    backupForgetMissing: () => invoke("backup_forget_missing"),
    renameVideo: (id, title, renameFiles) => invoke("rename_video", { id, title, renameFiles }),
    pickMediaFiles: async () => {
      const res = await dialog.open({
        multiple: true,
        title: "Pilih video atau audio",
        filters: [{ name: "Video dan audio", extensions: MEDIA_EXTENSIONS }],
      });
      if (!res) return null;
      return Array.isArray(res) ? res : [res];
    },
    importFiles: (paths, copy) => invoke("import_files", { paths, copy }),
    storageOverview: () => invoke("storage_overview"),
    deleteOrphanFiles: (paths) => invoke("delete_orphan_files", { paths }),
    onImportProgress: (cb) => listen<ImportProgress>("import://progress", (e) => cb(e.payload)),
    convertVideo: (id, filePath) => invoke("convert_video", { id, filePath }),
    onConvertProgress: (cb) => listen<ConvertProgress>("media://convert", (e) => cb(e.payload)),
    onFileDrop: (cb) =>
      getCurrentWebview().onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "over") return;
        if (p.type === "enter") cb({ kind: "over", paths: p.paths });
        else if (p.type === "drop") cb({ kind: "drop", paths: p.paths });
        else cb({ kind: "leave", paths: [] });
      }),

    listSubscriptions: () => invoke("list_subscriptions"),
    addSubscription: (url, quality, autoDownload, backfill) => invoke("add_subscription", { url, quality, autoDownload, backfill }),
    updateSubscription: (id, quality, autoDownload) => invoke("update_subscription", { id, quality, autoDownload }),
    deleteSubscription: (id) => invoke("delete_subscription", { id }),
    checkSubscriptions: (id) => invoke("check_subscriptions", { id: id ?? null }),
    subscriptionItems: (id) => invoke("subscription_items", { id }),
    downloadSubscriptionItem: (id, videoId) => invoke("download_subscription_item", { id, videoId }),
    skipSubscriptionItem: (id, videoId) => invoke("skip_subscription_item", { id, videoId }),
    onSubscriptionsChanged: (cb) => listen("subscriptions://changed", () => cb()),

    lanStatus: () => invoke("lan_status"),
    lanSearch: () => invoke("lan_search"),
    lanPermission: (ask) => invoke("lan_permission", { ask }),
    lanOpenSettings: () => invoke("lan_open_settings"),
    lanShare: (peerId, videoIds, collectionId = null) => invoke("lan_share", { peerId, videoIds, collectionId }),
    lanAcceptOffer: (offerId) => invoke("lan_accept_offer", { offerId }),
    lanDeclineOffer: (offerId) => invoke("lan_decline_offer", { offerId }),
    partyStart: (videoId, peerIds, position, paused) => invoke("party_start", { videoId, peerIds, position, paused }),
    partyUpdate: (videoId, position, paused, rate) => invoke("party_update", { videoId, position, paused, rate }),
    partyEnd: () => invoke("party_end"),
    partyJoin: (partyId) => invoke("party_join", { partyId }),
    partyPoll: () => invoke("party_poll"),
    partyControl: (action, position) => invoke("party_control", { action, position }),
    partyLeave: () => invoke("party_leave"),
    onPeers: (cb) => listen<Peer[]>("lan://peers", (e) => cb(e.payload)),
    onLanStatus: (cb) => listen<LanStatus>("lan://status", (e) => cb(e.payload)),
    onOffer: (cb) => listen<OfferNotice>("lan://offer", (e) => cb(e.payload)),
    onTransfer: (cb) => listen<TransferProgress>("lan://transfer", (e) => cb(e.payload)),
    onPartyInvite: (cb) => listen<InviteNotice>("lan://party-invite", (e) => cb(e.payload)),
    onPartyControl: (cb) => listen<PartyControl>("lan://party-control", (e) => cb(e.payload)),
    onPartyMembers: (cb) => listen<string[]>("lan://party-members", (e) => cb(e.payload)),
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
