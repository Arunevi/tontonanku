// Isi menu klik kanan / titik tiga untuk video dan koleksi, dipakai di banyak halaman.
import {
  Clapperboard,
  FolderInput,
  FolderMinus,
  FolderOpen,
  FolderPlus,
  Heart,
  HeartOff,
  Info,
  Link,
  ListEnd,
  ListStart,
  Pencil,
  Play,
  Plus,
  Send,
  Trash2,
} from "@lucide/svelte";
import { api, isAndroid, isTauri } from "./api";
import { copyText } from "./clipboard";
import { store, type MenuItem } from "./store.svelte";
import type { Collection, Video } from "./types";

export interface VideoMenuOptions {
  /** Putar video ini (bila tidak diisi, baris "Putar" tidak ditampilkan). */
  play?: () => void;
  /** Koleksi yang sedang dibuka: tawarkan "Keluarkan dari koleksi ini". */
  collection?: Collection | null;
}

export function videoMenu(video: Video, opts: VideoMenuOptions = {}): MenuItem[] {
  // Video dari perangkat lain (nonton bareng) tidak ada di pustaka ini.
  if (video.remote) return opts.play ? [{ label: "Putar", icon: Play, action: opts.play }] : [];
  const items: MenuItem[] = [];
  if (opts.play) items.push({ label: "Putar", icon: Play, action: opts.play });
  items.push(
    { label: "Putar berikutnya", icon: ListStart, action: () => store.playNextInQueue(video) },
    { label: "Tambah ke antrean", icon: ListEnd, action: () => store.addToQueue(video) },
    "sep",
    video.favorite
      ? { label: "Hapus dari favorit", icon: HeartOff, action: () => store.toggleFavorite(video) }
      : { label: "Tambah ke favorit", icon: Heart, action: () => store.toggleFavorite(video) },
    { label: "Simpan ke koleksi…", icon: FolderPlus, action: () => (store.collecting = video) },
  );
  const c = opts.collection;
  if (c && video.collectionIds.includes(c.id)) {
    items.push({ label: `Keluarkan dari ${c.name}`, icon: FolderMinus, action: () => removeFromCollection(video, c) });
  }
  items.push(
    "sep",
    { label: "Ganti nama…", icon: Pencil, action: () => (store.renaming = video) },
    { label: "Kirim ke perangkat lain…", icon: Send, action: () => (store.sharing = { videos: [video] }) },
  );
  if (/^https?:\/\//.test(video.sourceUrl)) {
    items.push({ label: "Salin tautan asli", icon: Link, action: () => copyLink(video.sourceUrl) });
  }
  if (isTauri && !isAndroid && video.filePath) {
    items.push({
      label: "Tampilkan di folder",
      icon: FolderOpen,
      action: () => api.revealFile(video.id, video.filePath).catch((e) => store.error(e)),
    });
  }
  items.push(
    { label: "Detail berkas", icon: Info, action: () => (store.inspecting = video) },
    "sep",
    { label: "Hapus video…", icon: Trash2, danger: true, action: () => (store.deleting = video) },
  );
  return items;
}

async function copyLink(url: string) {
  const ok = await copyText(url);
  store.toast(ok ? { tone: "success", title: "Tautan disalin" } : { tone: "error", title: "Tautan gagal disalin" }, 2500);
}

async function removeFromCollection(video: Video, c: Collection) {
  try {
    await api.setInCollection(c.id, video.id, false);
    video.collectionIds = video.collectionIds.filter((x) => x !== c.id);
    store.toast({ tone: "info", title: `Dikeluarkan dari ${c.name}`, message: video.title });
    await store.refreshMeta();
    store.bumpLibrary();
  } catch (e) {
    store.error(e);
  }
}

/** Menu untuk satu koleksi (menu kiri, halaman Koleksi). */
export function collectionMenu(c: Collection): MenuItem[] {
  return [
    { label: "Buka", icon: Clapperboard, action: () => store.openCollection(c.id) },
    { label: "Putar semua", icon: Play, action: () => store.playCollection(c) },
    "sep",
    { label: "Buat subkoleksi…", icon: FolderPlus, action: () => (store.collectionDialog = { kind: "create", parentId: c.id }) },
    { label: "Ubah nama…", icon: Pencil, action: () => (store.collectionDialog = { kind: "rename", collection: c }) },
    { label: "Pindahkan…", icon: FolderInput, action: () => (store.collectionDialog = { kind: "move", collection: c }) },
    { label: "Kirim ke perangkat lain…", icon: Send, action: () => store.shareCollection(c) },
    "sep",
    { label: "Hapus koleksi…", icon: Trash2, danger: true, action: () => (store.collectionDialog = { kind: "delete", collection: c }) },
  ];
}

/** Menu untuk area koleksi yang kosong (judul "Koleksimu", halaman Koleksi). */
export function collectionAreaMenu(): MenuItem[] {
  return [{ label: "Buat koleksi baru…", icon: Plus, action: () => (store.collectionDialog = { kind: "create", parentId: null }) }];
}
