export type Quality = "best" | "1080p" | "720p" | "audio";
export type SortBy = "newest" | "title" | "duration" | "recently_played";
export type Theme = "dark" | "light";

export interface Subtitle {
  lang: string;
  path: string;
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
}

export interface Collection {
  id: number;
  name: string;
  createdAt: number;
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
}

export interface InspectResult {
  entries: Entry[];
  playlistTitle: string | null;
  currentId: string | null;
  existingIds: string[];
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
