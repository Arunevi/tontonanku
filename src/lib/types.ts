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

export type JobStatus = "queued" | "running" | "processing" | "completed" | "failed" | "canceled";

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
}

export interface Settings {
  downloadDir: string;
  defaultQuality: Quality;
  maxParallel: number;
  theme: Theme;
  autoplayNext: boolean;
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
