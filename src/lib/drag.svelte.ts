// Drag video dengan pointer (bukan HTML5 drag-and-drop, yang di Windows ditangkap
// WebView2 untuk menjatuhkan berkas). Dipakai untuk mengatur urutan video di galeri
// dan memasukkan video ke koleksi di menu kiri.
import type { Video } from "./types";

export type DropTarget = { kind: "collection"; id: number } | { kind: "video"; id: string; after: boolean };
type DropHandler = (video: Video, target: DropTarget) => void;

class DragState {
  video = $state<Video | null>(null);
  x = $state(0);
  y = $state(0);
  target = $state<DropTarget | null>(null);
  /** Benar sesaat setelah drag selesai, supaya klik yang menyusul tidak memutar video. */
  justDropped = false;
  handlers = new Set<DropHandler>();
}

export const drag = new DragState();

/** Daftarkan penanganan drop; kembalikan fungsi untuk melepasnya. */
export function onDrop(handler: DropHandler): () => void {
  drag.handlers.add(handler);
  return () => drag.handlers.delete(handler);
}

function targetAt(x: number, y: number, selfId: string): DropTarget | null {
  const el = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-drop-collection],[data-drop-video]");
  if (!el) return null;
  if (el.dataset.dropCollection) return { kind: "collection", id: Number(el.dataset.dropCollection) };
  const id = el.dataset.dropVideo;
  if (!id || id === selfId) return null;
  const r = el.getBoundingClientRect();
  return { kind: "video", id, after: x > r.left + r.width / 2 };
}

/** Panggil dari `onpointerdown` kartu video. Drag baru dimulai setelah pointer bergeser 8 px. */
export function beginDrag(e: PointerEvent, video: Video) {
  if (e.button !== 0) return;
  const sx = e.clientX;
  const sy = e.clientY;
  let started = false;

  const move = (ev: PointerEvent) => {
    if (!started) {
      if (Math.hypot(ev.clientX - sx, ev.clientY - sy) < 8) return;
      started = true;
      drag.video = video;
      document.body.classList.add("select-none", "cursor-grabbing");
    }
    drag.x = ev.clientX;
    drag.y = ev.clientY;
    drag.target = targetAt(ev.clientX, ev.clientY, video.id);
  };

  const finish = (drop: boolean) => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", cancel);
    window.removeEventListener("keydown", esc);
    if (!started) return;
    const target = drop ? drag.target : null;
    drag.video = null;
    drag.target = null;
    document.body.classList.remove("select-none", "cursor-grabbing");
    drag.justDropped = true;
    setTimeout(() => (drag.justDropped = false), 0);
    if (target) drag.handlers.forEach((h) => h(video, target));
  };
  const up = () => finish(true);
  const cancel = () => finish(false);
  const esc = (ev: KeyboardEvent) => ev.key === "Escape" && finish(false);

  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", cancel);
  window.addEventListener("keydown", esc);
}
