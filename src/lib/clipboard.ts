import { errorTitle } from "./format";
import type { AppError, DownloadJob } from "./types";

/** Menyalin teks ke clipboard, dengan cadangan untuk WebView yang menolak Clipboard API. */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand("copy");
    ta.remove();
    return ok;
  }
}

/** Teks laporan error yang enak ditempel ke chat/issue. */
export function errorReport(error: AppError, job?: Pick<DownloadJob, "title" | "url" | "quality" | "log">): string {
  const lines = [`${errorTitle(error)}: ${error.message}`];
  if (job) {
    lines.push(`Video: ${job.title}`, `URL: ${job.url}`, `Kualitas: ${job.quality}`);
  }
  lines.push(`Aplikasi: TontonanKu ${__APP_VERSION__} · ${navigator.userAgent}`);
  if (job?.log) lines.push("", "Log yt-dlp:", job.log);
  return lines.join("\n");
}
