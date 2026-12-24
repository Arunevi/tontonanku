/** "best", tinggi tertentu ("1080p", "480p", …) atau "audio". */
export type Quality = "best" | "audio" | `${number}p`;
export type SortBy = "newest" | "title" | "duration" | "recently_played" | "manual";
export type Theme = "dark" | "light";

export interface Subtitle {
  lang: string;
  path: string;
}

/** Satu berkas media milik video (resolusi tertentu, atau audio saja). */
export interface VideoFile {
  label: string;
  width: number | null;
  height: number | null;
  filePath: string;
  filesize: number;
  vcodec: string | null;
  acodec: string | null;
  fps: number | null;
  createdAt: number;
}

export interface Video {
  id: string;
  sourceUrl: string;
  title: string;
  channel: string;
  channelId: string;
  description: string;
  duration: number;
  width: number | null;
  height: number | null;
  filesize: number;
  filePath: string;
  thumbnailPath: string | null;
  subtitles: Subtitle[];
  audioOnly: boolean;
  uploadDate: string | null;
  downloadedAt: number;
  lastPosition: number;
  lastPlayedAt: number | null;
  favorite: boolean;
  collectionIds: number[];
  /** Semua berkas yang sudah diunduh (resolusi berbeda / audio). */
  files: VideoFile[];
  /** Resolusi yang tersedia di sumber (kosong bila belum diketahui). */
  availableHeights: number[];
  /** Hanya di sisi aplikasi: video diputar langsung dari perangkat lain (nonton bareng). */
  remote?: boolean;
}

export interface Collection {
  id: number;
  name: string;
  createdAt: number;
  /** Koleksi induk; null untuk koleksi teratas. */
  parentId: number | null;
  videoCount: number;
  coverPath: string | null;
}

export interface VideoQuery {
  search?: string;
  channel?: string | null;
  favoritesOnly?: boolean;
  collectionId?: number | null;
  sort?: SortBy;
}

export type JobStatus = "queued" | "running" | "processing" | "completed" | "failed" | "canceled" | "paused";

export interface DownloadJob {
  id: string;
  url: string;
  videoId: string;
  title: string;
  quality: Quality;
  status: JobStatus;
  stage: string;
  progress: number;
  downloadedBytes: number;
  totalBytes: number | null;
  speed: number | null;
  eta: number | null;
  part: number;
  error: AppError | null;
  warning: string | null;
  log: string | null;
  createdAt: number;
  finishedAt: number | null;
  /** Dilanjutkan manual: tetap berjalan walau Wi-Fi bukan pilihan. */
  force?: boolean;
}

export interface Entry {
  id: string;
  title: string;
  url: string;
  duration: number | null;
  /** Resolusi yang tersedia (hanya untuk video tunggal). */
  heights?: number[];
}

export interface InspectResult {
  entries: Entry[];
  playlistTitle: string | null;
  currentId: string | null;
  existingIds: string[];
  /** Per ID video: label kualitas yang sudah ada di galeri. */
  downloaded: Record<string, string[]>;
  /** Per ID video: label kualitas yang sedang diunduh/menunggu. */
  queued: Record<string, string[]>;
}

export interface EnqueueResult {
  added: DownloadJob[];
  skipped: string[];
  /** Ada unduhan baru yang langsung dijeda karena Wi-Fi bukan pilihan. */
  paused?: boolean;
  network?: NetStatus;
}

export interface NetStatus {
  ssid: string | null;
  /** wifi: nama terbaca; none: tidak memakai Wi-Fi; permission: perlu izin lokasi; unknown: tidak terbaca */
  state: "wifi" | "none" | "permission" | "unknown";
  /** Setidaknya satu Wi-Fi dipilih. */
  restricted: boolean;
  /** Unduhan boleh berjalan di jaringan ini. */
  allowed: boolean;
}

export interface WifiInfo {
  status: NetStatus;
  /** Nama Wi-Fi yang tersimpan di komputer ini. */
  saved: string[];
  platform: "mac" | "windows" | "linux";
}

export interface Settings {
  downloadDir: string;
  defaultQuality: Quality;
  maxParallel: number;
  theme: Theme;
  autoplayNext: boolean;
  /** Nonton bareng dan kirim video di jaringan lokal. */
  lanEnabled: boolean;
  deviceName: string;
  /** Wi-Fi yang boleh dipakai mengunduh. Kosong = semua jaringan boleh. */
  wifiAllowed: string[];
  /** Jenis bagian YouTube yang dilompati otomatis. Kosong = mati. */
  skipSegments: SegmentCategory[];
}

/** Kategori bagian video di SponsorBlock. */
export type SegmentCategory = "sponsor" | "selfpromo" | "interaction" | "intro" | "outro" | "preview" | "music_offtopic";

export interface Chapter {
  start: number;
  title: string;
}

export interface Segment {
  start: number;
  end: number;
  category: SegmentCategory;
}

/** Bab dan bagian yang bisa dilompati milik satu video. */
export interface Marks {
  chapters: Chapter[];
  segments: Segment[];
  checkedAt: number | null;
}

export interface ToolInfo {
  ytdlpVersion: string | null;
  ffmpegFound: boolean;
  denoFound: boolean;
}

export type ErrorKind = "invalid_url" | "ytdlp" | "disk_full" | "not_found" | "db" | "io" | "other";

export interface AppError {
  kind: ErrorKind;
  message: string;
}

export interface SubtitleJob {
  videoId: string;
  title: string;
  langs: string;
  status: "pending" | "running" | "failed";
  attempts: number;
  lastError: string | null;
  createdAt: number;
  nextAttemptAt: number;
}

export interface SubtitleOption {
  lang: string;
  name: string;
  auto: boolean;
}

export interface StreamInfo {
  codec: string | null;
  profile: string | null;
  width: number | null;
  height: number | null;
  fps: number | null;
  bitrate: number | null;
  pixFmt: string | null;
  sampleRate: number | null;
  channels: number | null;
  channelLayout: string | null;
  language: string | null;
}

export interface FileInspection {
  label: string;
  kind: "media" | "thumbnail" | "subtitle" | "info";
  path: string;
  exists: boolean;
  size: number;
  modified: number | null;
  container: string | null;
  duration: number | null;
  bitrate: number | null;
  video: StreamInfo | null;
  audio: StreamInfo | null;
  primary: boolean;
}

export interface Inspection {
  videoId: string;
  files: FileInspection[];
  extras: FileInspection[];
  totalSize: number;
  folder: string | null;
  probed: boolean;
}

export interface UpdateInfo {
  current: string;
  latest: string | null;
  available: boolean;
  notes: string | null;
  publishedAt: string | null;
  assetName: string | null;
  assetSize: number | null;
  pageUrl: string;
  installable: boolean;
}

export interface UpdateProgress {
  downloaded: number;
  total: number | null;
  stage: string;
}

export interface ToolState {
  name: string;
  label: string;
  ready: boolean;
}

export interface ToolsStatus {
  ready: boolean;
  installing: boolean;
  tools: ToolState[];
  folder: string | null;
}

export interface ToolsProgress {
  tool: string;
  label: string;
  index: number;
  count: number;
  downloaded: number;
  total: number | null;
  stage: string;
  done: boolean;
  error: string | null;
}

// ---------- Impor & penyimpanan ----------

export interface ConvertProgress {
  videoId: string;
  percent: number;
  stage: string;
  done: boolean;
}

export interface ImportProgress {
  index: number;
  count: number;
  name: string;
  stage: string;
}

export interface ImportResult {
  added: string[];
  skipped: string[];
}

export interface StorageFile {
  label: string;
  path: string;
  size: number;
  exists: boolean;
}

export interface StorageVideo {
  id: string;
  title: string;
  channel: string;
  thumbnailPath: string | null;
  duration: number;
  downloadedAt: number;
  lastPlayedAt: number | null;
  watched: number;
  favorite: boolean;
  /** Berkas impor yang tetap di tempat aslinya. */
  external: boolean;
  files: StorageFile[];
  extrasSize: number;
  totalSize: number;
}

export interface OrphanFile {
  path: string;
  name: string;
  size: number;
  modified: number | null;
  partial: boolean;
}

export interface StorageOverview {
  downloadDir: string;
  diskTotal: number | null;
  diskFree: number | null;
  librarySize: number;
  videos: StorageVideo[];
  orphans: OrphanFile[];
  orphansSize: number;
}

// ---------- Langganan ----------

export interface Subscription {
  id: number;
  url: string;
  title: string;
  kind: "channel" | "playlist";
  quality: Quality;
  autoDownload: boolean;
  createdAt: number;
  lastCheckedAt: number | null;
  lastError: string | null;
  newCount: number;
  itemCount: number;
}

export interface SubscriptionItem {
  subscriptionId: number;
  videoId: string;
  title: string;
  url: string;
  duration: number | null;
  status: "seen" | "new" | "queued" | "skipped";
  firstSeenAt: number;
  downloaded: boolean;
}

// ---------- Jaringan lokal ----------

export interface Peer {
  id: string;
  name: string;
  ip: string;
  port: number;
  os: string;
  /** Versi fitur kirim di perangkat itu: 1 = hanya satu video per kiriman. */
  shareVersion: number;
}

export interface ShareResult {
  /** Video yang ditawarkan. */
  count: number;
  /** Video yang dilewati karena berkasnya tidak ada di disk. */
  skipped: number;
}

export interface LanStatus {
  running: boolean;
  /**
   * "failed": belum bisa dimulai (dicoba terus); "blocked": sistem menahan izin jaringan
   * lokal; "offline": tidak tersambung ke jaringan lokal.
   */
  state: "off" | "failed" | "blocked" | "offline" | "ready";
  error: string | null;
  os: string;
  deviceName: string;
  port: number;
  peers: Peer[];
}

export interface OfferNotice {
  offerId: string;
  fromName: string;
  title: string;
  size: number;
  duration: number;
  /** Semua video dalam kiriman sudah ada di galeri. */
  already: boolean;
  count: number;
  alreadyCount: number;
  /** Nama koleksi bila yang dikirim satu koleksi. */
  collection: string | null;
}

export interface TransferProgress {
  offerId: string;
  title: string;
  received: number;
  total: number;
  done: boolean;
  error: string | null;
  videoId: string | null;
  /** Video ke berapa yang sedang diterima (mulai 1). */
  index: number;
  count: number;
  /** Judul video yang sedang diterima. */
  current: string;
  receivedCount: number;
  failedCount: number;
  collectionId: number | null;
}

export interface InviteNotice {
  partyId: string;
  hostName: string;
  title: string;
}

export interface PartyVideo {
  id: string;
  title: string;
  channel: string;
  duration: number;
  audioOnly: boolean;
  hasThumb: boolean;
}

export interface PartyState {
  partyId: string;
  hostName: string;
  video: PartyVideo;
  position: number;
  paused: boolean;
  rate: number;
  members: string[];
  streamUrl: string | null;
  thumbUrl: string | null;
  hasLocal: boolean;
}

export interface PartyControl {
  fromId: string;
  fromName: string;
  action: "play" | "pause" | "seek";
  position: number;
}

export interface HostInfo {
  partyId: string;
  members: string[];
  failed: string[];
}

/** Folder video dan apakah isinya selamat saat aplikasi dicopot (Android). */
export interface StorageLocation {
  dir: string;
  safe: boolean;
  /** Jumlah video yang masih di folder yang ikut terhapus. */
  atRisk: number;
}

export interface MoveProgress {
  index: number;
  count: number;
  title: string;
  done: boolean;
  failed: number;
}

/** Cadangan dari pemasangan sebelumnya yang ditemukan di folder video. */
export interface FoundBackup {
  createdAt: number;
  device: string;
  videos: number;
  present: number;
  collections: number;
}

export interface RestoreResult {
  videos: number;
  missing: number;
  collections: number;
  subscriptions: number;
}

export interface MissingInfo {
  total: number;
  downloadable: number;
}

/** Yang sedang diputar, diteruskan ke Android (layar kunci, notifikasi, PiP). Waktu dalam detik. */
export interface PlayerState {
  /** `false` = pemutar ditutup. */
  active: boolean;
  playing: boolean;
  title: string;
  artist: string;
  artwork: string | null;
  position: number;
  duration: number;
  rate: number;
  hasNext: boolean;
  autoPip: boolean;
  width: number;
  height: number;
  /** Letak video di layar: kiri, atas, kanan, bawah (piksel perangkat). */
  rect: [number, number, number, number] | null;
}
