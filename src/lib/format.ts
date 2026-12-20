import type { AppError, ErrorKind, Quality } from "./types";

export function formatDuration(seconds: number | null | undefined): string {
  if (!seconds || !isFinite(seconds) || seconds < 0) return "0:00";
  const s = Math.floor(seconds % 60);
  const m = Math.floor((seconds / 60) % 60);
  const h = Math.floor(seconds / 3600);
  const ss = s.toString().padStart(2, "0");
  return h > 0 ? `${h}:${m.toString().padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

export function formatBytes(bytes: number | null | undefined, digits = 1): string {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const v = bytes / Math.pow(1024, i);
  return `${v.toFixed(i === 0 ? 0 : digits).replace(".", ",")} ${units[i]}`;
}

export function formatSpeed(bps: number | null | undefined): string {
  return bps ? `${formatBytes(bps)}/d` : "—";
}

export function formatEta(sec: number | null | undefined): string {
  if (sec == null || !isFinite(sec)) return "—";
  if (sec < 60) return `${Math.max(1, Math.round(sec))} dtk`;
  if (sec < 3600) return `${Math.round(sec / 60)} mnt`;
  return `${Math.floor(sec / 3600)} j ${Math.round((sec % 3600) / 60)} mnt`;
}

const rtf = new Intl.RelativeTimeFormat("id", { numeric: "auto" });

export function formatRelative(ms: number): string {
  const diff = (ms - Date.now()) / 1000;
  const abs = Math.abs(diff);
  if (abs < 60) return "baru saja";
  if (abs < 3600) return rtf.format(Math.round(diff / 60), "minute");
  if (abs < 86400) return rtf.format(Math.round(diff / 3600), "hour");
  if (abs < 86400 * 30) return rtf.format(Math.round(diff / 86400), "day");
  return new Date(ms).toLocaleDateString("id-ID", { day: "numeric", month: "short", year: "numeric" });
}

export function resolutionLabel(height: number | null | undefined, audioOnly = false): string {
  if (audioOnly) return "Audio";
  if (!height) return "";
  if (height >= 2160) return "4K";
  if (height >= 1440) return "1440p";
  return `${height}p`;
}

/** Pilihan kualitas umum (dipakai di Pengaturan dan form Unduh). */
export const qualityChoices: Quality[] = ["best", "2160p", "1440p", "1080p", "720p", "480p", "360p", "audio"];

export function qualityLabel(q: string): string {
  if (q === "best") return "Terbaik";
  if (q === "audio") return "Audio saja";
  if (q === "2160p") return "4K (2160p)";
  return q;
}

/** Urutan tampilan: resolusi tertinggi dulu, audio terakhir. */
export function qualityRank(q: string): number {
  if (q === "best") return 100000;
  if (q === "audio") return -1;
  return parseInt(q, 10) || 0;
}

const errorTitles: Record<ErrorKind, string> = {
  invalid_url: "URL tidak valid",
  ytdlp: "yt-dlp gagal",
  disk_full: "Disk penuh",
  not_found: "Tidak ditemukan",
  db: "Kesalahan database",
  io: "Kesalahan berkas",
  other: "Terjadi kesalahan",
};

export function toAppError(e: unknown): AppError {
  if (e && typeof e === "object" && "kind" in e && "message" in e) return e as AppError;
  return { kind: "other", message: e instanceof Error ? e.message : String(e) };
}

export function errorTitle(e: AppError): string {
  return errorTitles[e.kind] ?? errorTitles.other;
}

export function subtitleLabel(lang: string): string {
  const base = lang.split(/[-_]/)[0];
  const names: Record<string, string> = { id: "Indonesia", en: "Inggris", ja: "Jepang", ko: "Korea", ms: "Melayu" };
  const name = names[base] ?? lang.toUpperCase();
  return lang.includes("orig") ? `${name} (otomatis)` : name;
}
