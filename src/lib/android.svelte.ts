// Pemutar di Android: notifikasi media, layar terkunci, putar di latar, dan Picture in Picture.
// WebView Android tidak punya Media Session maupun PiP untuk <video>, jadi keduanya diurus
// kode Android (PlaybackService.kt dan MainActivity.kt). Tombolnya dikirim kembali ke halaman
// sebagai event "ttk-player".
import { isAndroid } from "./api";

export type PlayerAction = "play" | "pause" | "next" | "back" | "forward" | "seek" | "stop";

class AndroidPlayer {
  /** Aplikasi sedang tampil sebagai jendela PiP kecil: hanya videonya yang ditampilkan. */
  pip = $state(false);
  /** HP ini punya PiP (diketahui setelah video pertama diputar). */
  pipAvailable = $state(false);
  /** Masuk PiP sendiri saat aplikasi ditinggalkan. Bila mati, suaranya tetap jalan di latar. */
  autoPip = $state(typeof localStorage === "undefined" || localStorage.getItem("ttk.autoPip") !== "0");

  setAutoPip(on: boolean) {
    this.autoPip = on;
    localStorage.setItem("ttk.autoPip", on ? "1" : "0");
  }
}

export const androidPlayer = new AndroidPlayer();

let onAction: ((action: PlayerAction, value: number) => void) | null = null;

/** Pemutar yang sedang terbuka menerima tombol dari notifikasi, layar kunci, headset, dan PiP. */
export function listenPlayerActions(fn: (action: PlayerAction, value: number) => void) {
  onAction = fn;
  return () => {
    if (onAction === fn) onAction = null;
  };
}

if (isAndroid && typeof window !== "undefined") {
  window.addEventListener("ttk-player", (e) => {
    const { action, value } = (e as CustomEvent<{ action: PlayerAction | "pip"; value: number }>).detail;
    if (action === "pip") androidPlayer.pip = value === 1;
    else onAction?.(action, value);
  });
}

/**
 * Letak gambar video di layar dalam piksel perangkat, tanpa bidang hitam di sisinya.
 * Dipakai Android untuk animasi masuk PiP. `null` bila videonya tidak terlihat utuh.
 */
export function videoRect(v: HTMLVideoElement): [number, number, number, number] | null {
  const box = v.getBoundingClientRect();
  if (!v.videoWidth || !v.videoHeight || box.width < 1 || box.height < 1) return null;
  const scale = Math.min(box.width / v.videoWidth, box.height / v.videoHeight);
  const w = v.videoWidth * scale;
  const h = v.videoHeight * scale;
  const left = box.left + (box.width - w) / 2;
  const top = box.top + (box.height - h) / 2;
  if (left < -1 || top < -1 || left + w > window.innerWidth + 1 || top + h > window.innerHeight + 1) return null;
  const dpr = window.devicePixelRatio || 1;
  return [left, top, left + w, top + h].map((n) => Math.round(n * dpr)) as [number, number, number, number];
}
