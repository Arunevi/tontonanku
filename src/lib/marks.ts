// Bab dan bagian yang dilompati otomatis (data SponsorBlock, lihat src-tauri/src/marks.rs).
import type { Chapter, Segment, SegmentCategory } from "./types";

export const segmentLabels: Record<SegmentCategory, string> = {
  sponsor: "Sponsor",
  selfpromo: "Promosi sendiri",
  interaction: "Ajakan like & subscribe",
  intro: "Intro",
  outro: "Penutup",
  preview: "Cuplikan",
  music_offtopic: "Bagian bukan musik",
};

/** Satu lompatan: gabungan bagian yang bertumpuk atau bersambung. */
export interface Skip {
  start: number;
  end: number;
  label: string;
}

/** Bagian dengan jenis yang dipilih pengguna; yang bertumpuk digabung supaya cukup sekali lompat. */
export function buildSkips(segments: Segment[], wanted: SegmentCategory[], duration: number): Skip[] {
  const out: Skip[] = [];
  const list = segments.filter((s) => wanted.includes(s.category) && s.start < duration).sort((a, b) => a.start - b.start);
  for (const s of list) {
    const end = Math.min(s.end, duration);
    const last = out[out.length - 1];
    if (last && s.start <= last.end + 0.5) last.end = Math.max(last.end, end);
    else if (end - s.start >= 1) out.push({ start: s.start, end, label: segmentLabels[s.category] });
  }
  return out;
}

/** Lompatan yang berlaku di posisi `time`. Sisa di bawah setengah detik dibiarkan saja. */
export function skipAt(skips: Skip[], time: number): Skip | null {
  return skips.find((s) => time >= s.start && time < s.end - 0.5) ?? null;
}

export function chapterAt(chapters: Chapter[], time: number): Chapter | null {
  let found: Chapter | null = null;
  for (const c of chapters) {
    if (c.start > time + 0.01) break;
    found = c;
  }
  return found;
}
