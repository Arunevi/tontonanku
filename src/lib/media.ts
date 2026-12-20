// Satu elemen <video> untuk seluruh aplikasi.
//
// Jendela Picture in Picture bawaan Mac/Windows terikat pada elemen <video> tertentu.
// Kalau setiap video baru memakai elemen baru, jendela PiP tertinggal di elemen lama
// (layar hitam) saat pindah ke video berikutnya. Dengan satu elemen bersama, pemutar
// cukup mengganti `src`, dan PiP ikut memutar video berikutnya.

export interface MediaOwner {
  /** Dipanggil saat pemutar lain mengambil alih elemen (simpan posisi, lepas event). */
  release(): void;
}

let el: HTMLVideoElement | null = null;
let parking: HTMLDivElement | null = null;
let owner: MediaOwner | null = null;

function ensure(): HTMLVideoElement {
  if (!el) {
    el = document.createElement("video");
    el.playsInline = true;
    el.preload = "auto";
  }
  return el;
}

/** Tempat elemen menunggu di antara dua pemutar. Tetap terhubung ke dokumen supaya PiP tidak tertutup. */
function parkingLot(): HTMLDivElement {
  if (!parking) {
    parking = document.createElement("div");
    parking.setAttribute("aria-hidden", "true");
    parking.style.cssText = "position:fixed;left:0;top:0;width:1px;height:1px;opacity:0;pointer-events:none;overflow:hidden;";
    document.body.appendChild(parking);
  }
  return parking;
}

/** Elemen video bersama (dibuat bila belum ada). Dipakai juga oleh sinkronisasi nonton bareng. */
export function sharedVideo(): HTMLVideoElement {
  return ensure();
}

/** Ambil elemen video bersama. Pemilik sebelumnya diberi tahu lebih dulu. */
export function claimVideo(next: MediaOwner): HTMLVideoElement {
  if (owner && owner !== next) owner.release();
  owner = next;
  return ensure();
}

export function ownsVideo(who: MediaOwner): boolean {
  return owner === who;
}

/** Lepas kepemilikan tanpa menghentikan media (dipakai saat video lain langsung menyusul). */
export function releaseVideo(who: MediaOwner) {
  if (owner === who) owner = null;
}

/** Pindahkan elemen ke tempat tunggu bila masih berada di `container`. */
export function parkVideo(container: HTMLElement) {
  if (el && el.parentElement === container) parkingLot().appendChild(el);
}

/** Video sedang diputar di jendela PiP. */
export function videoInPip(v: HTMLVideoElement): boolean {
  const w = v as HTMLVideoElement & { webkitPresentationMode?: string };
  return document.pictureInPictureElement === v || w.webkitPresentationMode === "picture-in-picture";
}
