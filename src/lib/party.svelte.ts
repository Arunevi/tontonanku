// Sinkronisasi nonton bareng di jaringan lokal.
//
// - Tuan rumah: setiap putar/jeda/geser/ganti kecepatan dikirim ke mesin (Rust), yang
//   menyimpan keadaan terakhir. Anggota mengambil keadaan itu berkala.
// - Anggota: keadaan dari tuan rumah diterapkan ke pemutar sendiri (posisi selisih
//   > 0,8 detik digeser). Tombol putar/jeda/geser milik anggota diteruskan ke tuan rumah.
//
// Elemen <video> di aplikasi hanya satu (lihat media.ts), jadi cukup didengarkan sekali.
import { api } from "./api";
import { sharedVideo } from "./media";
import { store } from "./store.svelte";
import type { PartyState, Video } from "./types";

/** Perubahan yang kita buat sendiri dari sinkronisasi tidak boleh dikirim balik. */
let quietUntil = 0;
let lastPushedVideo: string | null = null;
let polling = false;
let failures = 0;
let opening: string | null = null;

function quiet(ms = 700) {
  quietUntil = Date.now() + ms;
}

function pushHost() {
  const p = store.player;
  if (store.party?.role !== "host" || !p || p.video.remote) return;
  const v = sharedVideo();
  lastPushedVideo = p.video.id;
  api.partyUpdate(p.video.id, v.currentTime || 0, v.paused, v.playbackRate || 1).catch(() => {});
}

function onLocal(kind: string) {
  const party = store.party;
  if (!party) return;
  if (party.role === "host") {
    pushHost();
    return;
  }
  if (Date.now() < quietUntil || kind === "ratechange") return;
  const v = sharedVideo();
  const action = kind === "play" ? "play" : kind === "pause" ? "pause" : "seek";
  api.partyControl(action, v.currentTime || 0).catch(() => {});
}

/** Video sementara untuk diputar langsung dari tuan rumah. */
function remoteVideo(s: PartyState): Video {
  const url = s.streamUrl ?? "";
  return {
    id: s.video.id,
    sourceUrl: "",
    title: s.video.title,
    channel: s.video.channel || s.hostName,
    channelId: "",
    description: "",
    duration: s.video.duration,
    width: null,
    height: null,
    filesize: 0,
    filePath: url,
    thumbnailPath: s.thumbUrl,
    subtitles: [],
    audioOnly: s.video.audioOnly,
    uploadDate: null,
    downloadedAt: Date.now(),
    lastPosition: 0,
    lastPlayedAt: null,
    favorite: false,
    collectionIds: [],
    files: [{ label: "best", width: null, height: null, filePath: url, filesize: 0, vcodec: null, acodec: null, fps: null, createdAt: Date.now() }],
    availableHeights: [],
    remote: true,
  };
}

async function openFor(s: PartyState) {
  if (opening === s.video.id) return;
  opening = s.video.id;
  try {
    let video: Video | null = null;
    if (s.hasLocal) video = await api.getVideo(s.video.id).catch(() => null);
    video ??= remoteVideo(s);
    if (store.party?.role !== "member") return;
    quiet(1500);
    store.player = { video, queue: [], mode: store.player?.mode ?? "watch", resume: false };
  } finally {
    opening = null;
  }
}

function apply(s: PartyState) {
  if (!store.party) return;
  store.party.members = s.members;
  if (store.player?.video.id !== s.video.id) {
    openFor(s);
    return;
  }
  const v = sharedVideo();
  if (v.readyState < 1) return;
  if (Math.abs((v.playbackRate || 1) - s.rate) > 0.01) {
    quiet();
    v.playbackRate = s.rate;
  }
  if (Math.abs(v.currentTime - s.position) > 0.8) {
    quiet();
    v.currentTime = s.position;
  }
  if (s.paused && !v.paused) {
    quiet();
    v.pause();
  } else if (!s.paused && v.paused) {
    quiet();
    v.play().catch(() => {});
  }
}

async function tick() {
  const party = store.party;
  if (!party) {
    failures = 0;
    lastPushedVideo = null;
    return;
  }
  if (party.role === "host") {
    // Kirim berkala supaya posisi tetap tepat, dan segera saat video berganti.
    if (store.player && store.player.video.id !== lastPushedVideo) pushHost();
    return;
  }
  if (polling) return;
  polling = true;
  try {
    const s = await api.partyPoll();
    failures = 0;
    if (!s) {
      store.toast({ tone: "info", title: "Nonton bareng selesai", message: `${party.hostName} mengakhiri nonton bareng.` });
      store.party = null;
      if (store.player?.video.remote) store.stopPlayer();
      return;
    }
    apply(s);
  } catch {
    failures++;
    if (failures >= 12) {
      store.toast({ tone: "error", title: "Terputus dari nonton bareng", message: `${party.hostName} tidak menjawab lagi.` }, 8000);
      store.endParty();
      failures = 0;
    }
  } finally {
    polling = false;
  }
}

let started = false;

export function initParty() {
  if (started) return;
  started = true;
  const v = sharedVideo();
  for (const ev of ["play", "pause", "seeked", "ratechange"]) v.addEventListener(ev, () => onLocal(ev));
  setInterval(tick, 700);
  setInterval(() => store.party?.role === "host" && pushHost(), 2500);
  api.onPartyControl((c) => {
    if (store.party?.role !== "host") return;
    const el = sharedVideo();
    if (Math.abs(el.currentTime - c.position) > 0.5) el.currentTime = c.position;
    if (c.action === "play") el.play().catch(() => {});
    if (c.action === "pause") el.pause();
    const verb = c.action === "play" ? "memutar" : c.action === "pause" ? "menjeda" : "menggeser video";
    store.toast({ tone: "info", title: `${c.fromName} ${verb}` }, 1800);
    pushHost();
  });
}
