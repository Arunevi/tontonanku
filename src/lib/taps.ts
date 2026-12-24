// Ketukan jari di atas video (HP), seperti YouTube: ketuk dua kali di sisi kanan maju 10 detik,
// di sisi kiri mundur 10 detik. Ketukan berikutnya di sisi yang sama menambah 10 detik lagi.

export const SEEK_STEP = 10;
/** Jeda terpanjang antara dua ketukan supaya dihitung ketuk dua kali. */
export const DOUBLE_TAP_MS = 300;
/** Setelah lompatan pertama, ketukan susulan boleh sedikit lebih santai. */
export const REPEAT_TAP_MS = 700;

/** -1 = sisi kiri, 1 = sisi kanan, 0 = tengah. */
export type Side = -1 | 0 | 1;

export type TapResult =
  /** Ketukan pertama: baru berarti bila tidak disusul ketukan kedua. */
  | { kind: "single" }
  /** Lompat sekali; `total` = jumlah detik sejak ketuk dua kali pertama. */
  | { kind: "seek"; side: -1 | 1; total: number }
  /** Ketuk dua kali di tengah. */
  | { kind: "center" };

export function tapSide(ratio: number): Side {
  return ratio < 0.4 ? -1 : ratio > 0.6 ? 1 : 0;
}

export class TapTracker {
  private at = -Infinity;
  private side: Side = 0;
  private total = 0;

  /** `ratio` = posisi mendatar ketukan (0 kiri, 1 kanan), `now` dalam milidetik. */
  tap(ratio: number, now: number): TapResult {
    const side = tapSide(ratio);
    const follows = side === this.side && now - this.at <= (this.total ? REPEAT_TAP_MS : DOUBLE_TAP_MS);
    this.at = now;
    this.side = side;
    if (!follows) {
      this.total = 0;
      return { kind: "single" };
    }
    if (side === 0) {
      this.reset();
      return { kind: "center" };
    }
    this.total += SEEK_STEP;
    return { kind: "seek", side, total: this.total };
  }

  reset() {
    this.at = -Infinity;
    this.total = 0;
  }
}
