// Backend tiruan untuk pengembangan UI di browser (tanpa Tauri).
// Thumbnail dibuat sebagai SVG lokal, jadi tetap tanpa request internet.
import type { Backend } from "./api";
import { descendantIds } from "./collections";
import type { Collection, DownloadJob, Marks, Settings, SubtitleJob, Video } from "./types";

const palettes = [
  ["#1e1b4b", "#7c3aed", "#f472b6"],
  ["#0c4a6e", "#0ea5e9", "#a5f3fc"],
  ["#431407", "#ea580c", "#fde68a"],
  ["#052e16", "#16a34a", "#bef264"],
  ["#1f2937", "#475569", "#e2e8f0"],
  ["#4c0519", "#e11d48", "#fecdd3"],
  ["#172554", "#2563eb", "#fbbf24"],
  ["#3b0764", "#c026d3", "#fdba74"],
];

function thumb(i: number, kind: "mountain" | "city" | "wave" | "sun"): string {
  const [a, b, c] = palettes[i % palettes.length];
  const shapes: Record<typeof kind, string> = {
    mountain: `<path d="M0 260 L120 150 L200 210 L300 110 L420 230 L480 190 L480 270 L0 270Z" fill="${a}" opacity=".85"/><path d="M0 270 L90 200 L190 250 L320 170 L480 250 L480 270Z" fill="${a}"/><circle cx="360" cy="80" r="34" fill="${c}" opacity=".9"/>`,
    city: Array.from({ length: 14 }, (_, k) => {
      const w = 26 + ((k * 13) % 18);
      const h = 60 + ((k * 47) % 120);
      return `<rect x="${k * 36}" y="${270 - h}" width="${w}" height="${h}" fill="${a}" opacity="${0.7 + (k % 3) * 0.1}"/>`;
    }).join("") + `<circle cx="110" cy="70" r="26" fill="${c}" opacity=".8"/>`,
    wave: `<path d="M0 190 Q120 150 240 190 T480 190 V270 H0Z" fill="${a}" opacity=".6"/><path d="M0 220 Q120 180 240 220 T480 220 V270 H0Z" fill="${a}"/><circle cx="240" cy="110" r="44" fill="${c}" opacity=".85"/>`,
    sun: `<circle cx="240" cy="150" r="90" fill="${c}" opacity=".9"/><rect y="200" width="480" height="70" fill="${a}"/><rect y="215" width="480" height="4" fill="${c}" opacity=".4"/><rect y="235" width="480" height="3" fill="${c}" opacity=".3"/>`,
  };
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 480 270"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${b}"/><stop offset="1" stop-color="${a}"/></linearGradient></defs><rect width="480" height="270" fill="url(#g)"/>${shapes[kind]}</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

const kinds = ["mountain", "city", "wave", "sun"] as const;
const DAY = 86400000;
const now = Date.now();

const seed: Array<[string, string, number, number, number]> = [
  ["Menjelajah Gunung Rinjani: Pendakian 3 Hari ke Puncak", "Jejak Nusantara", 1834, 1080, 1],
  ["Belajar Rust dari Nol — Ownership & Borrowing", "Kode Santai", 2710, 1080, 3],
  ["Resep Rendang Padang Asli yang Empuk dan Meresap", "Dapur Bunda", 924, 1080, 2],
  ["Lo-fi Hujan di Jakarta — 1 Jam untuk Fokus", "Senja Beats", 3600, 0, 4],
  ["Dokumenter: Kehidupan Bawah Laut Raja Ampat", "Biru Indonesia", 2985, 2160, 6],
  ["Review Kamera Mirrorless Terbaik 2026", "Gadget Jujur", 1120, 1080, 9],
  ["Tutorial Svelte 5 Runes untuk Pemula", "Kode Santai", 1530, 720, 11],
  ["Jalan-jalan Malam di Kyoto (Tanpa Narasi)", "Langkah Kecil", 2245, 1440, 14],
  ["Cara Membuat Kopi Tubruk yang Nikmat", "Dapur Bunda", 488, 720, 20],
  ["Sejarah Singkat Kerajaan Majapahit", "Cerita Masa Lalu", 1760, 1080, 25],
  ["Timelapse Matahari Terbit di Bromo", "Jejak Nusantara", 312, 2160, 31],
  ["Podcast: Hidup Minimalis di Kota Besar", "Obrolan Pagi", 4210, 0, 40],
];

/** Urutan manual hasil drag (mock). */
const manualOrder = new Map<string, number>();

let videos: Video[] = seed.map(([title, channel, duration, height, ago], i) => ({
  id: `mock${i}`,
  sourceUrl: `https://www.youtube.com/watch?v=mock${i}`,
  title,
  channel,
  channelId: channel,
  description: "",
  duration,
  width: height ? Math.round((height * 16) / 9) : null,
  height: height || null,
  filesize: Math.round(duration * (height ? height * 900 : 16000)),
  filePath: `/mock/${i}.mp4`,
  thumbnailPath: thumb(i, kinds[i % kinds.length]),
  subtitles: i % 3 === 0 ? [{ lang: "id", path: "" }, { lang: "en", path: "" }] : [],
  audioOnly: height === 0,
  uploadDate: null,
  downloadedAt: now - ago * DAY,
  lastPosition: [0, 2, 4, 7].includes(i) ? duration * [0.42, 0.18, 0.65, 0.3][[0, 2, 4, 7].indexOf(i)] : 0,
  lastPlayedAt: [0, 2, 4, 7].includes(i) ? now - (i + 1) * 3600000 : null,
  favorite: [1, 4, 7, 10].includes(i),
  collectionIds: i % 4 === 0 ? [1] : i % 3 === 0 ? [2] : [],
  files: [
    {
      label: height ? `${height}p` : "audio",
      width: height ? Math.round((height * 16) / 9) : null,
      height: height || null,
      filePath: `/mock/${i}.mp4`,
      filesize: Math.round(duration * (height ? height * 900 : 16000)),
      vcodec: height ? "avc1.640028" : null,
      acodec: "mp4a.40.2",
      fps: height ? 30 : null,
      createdAt: now - ago * DAY,
    },
    ...(i === 0
      ? [{ label: "480p", width: 854, height: 480, filePath: "/mock/0 480p.mp4", filesize: 98e6, vcodec: "avc1.4d401e", acodec: "mp4a.40.2", fps: 30, createdAt: now }]
      : []),
  ],
  availableHeights: height ? [1080, 720, 480, 360].filter((h) => h <= Math.max(height, 1080)) : [],
}));

let collections: Omit<Collection, "videoCount" | "coverPath">[] = [
  { id: 1, name: "Petualangan Alam", createdAt: now - 10 * DAY, parentId: null },
  { id: 2, name: "Musik", createdAt: now - 5 * DAY, parentId: null },
  { id: 3, name: "Belajar Ngoding", createdAt: now - 2 * DAY, parentId: null },
  { id: 4, name: "Senja Beats", createdAt: now - 4 * DAY, parentId: 2 },
  { id: 5, name: "Lo-fi", createdAt: now - 3 * DAY, parentId: 4 },
];
videos[3].collectionIds.push(5);
videos[1].collectionIds.push(3);
videos[6].collectionIds.push(3);

let settings: Settings = {
  downloadDir: "/Users/kamu/Movies/TontonanKu",
  defaultQuality: "best",
  maxParallel: 2,
  theme: "dark",
  autoplayNext: true,
  lanEnabled: false,
  deviceName: "MacBook Kamu",
  wifiAllowed: [],
  skipSegments: ["sponsor"],
};

const jobListeners = new Set<(j: DownloadJob) => void>();
const removedListeners = new Set<(ids: string[]) => void>();
const libListeners = new Set<() => void>();
const subListeners = new Set<() => void>();

let subtitleJobs: SubtitleJob[] = [
  {
    videoId: "mock5",
    title: "Review Kamera Mirrorless Terbaik 2026",
    langs: "id,en",
    status: "failed",
    attempts: 1,
    lastError: "YouTube membatasi permintaan (HTTP 429).",
    createdAt: Date.now() - 3600000,
    nextAttemptAt: Date.now() + 25 * 60000,
  },
];

function job(partial: Partial<DownloadJob>): DownloadJob {
  return {
    id: crypto.randomUUID(),
    url: "https://www.youtube.com/watch?v=x",
    videoId: crypto.randomUUID(),
    title: "Video",
    quality: "best",
    status: "queued",
    stage: "Menunggu giliran",
    progress: 0,
    downloadedBytes: 0,
    totalBytes: null,
    speed: null,
    eta: null,
    part: 0,
    error: null,
    warning: null,
    log: null,
    createdAt: Date.now(),
    finishedAt: null,
    ...partial,
  };
}

let jobs: DownloadJob[] = [
  job({ title: "Festival Lampion Waisak di Borobudur 2026", status: "running", stage: "Mengunduh", progress: 62, downloadedBytes: 412e6, totalBytes: 664e6, speed: 8.4e6, eta: 31, part: 1 }),
  job({ title: "Panduan Lengkap Fotografi Ponsel", status: "running", stage: "Mengunduh bagian 2", progress: 18, downloadedBytes: 9.1e6, totalBytes: 50e6, speed: 3.2e6, eta: 13, part: 2, quality: "1080p" }),
  job({ title: "Musik Gamelan Jawa — Kompilasi Santai", quality: "audio" }),
  job({ title: "Video yang sudah dihapus pemiliknya", status: "failed", stage: "Gagal", error: { kind: "ytdlp", message: "Video tidak tersedia (mungkin dihapus atau dibatasi wilayah)." }, log: "ERROR: [youtube] abc: Video unavailable" }),
  job({ title: "Wisata Kuliner Malam di Yogyakarta", status: "completed", stage: "Selesai", progress: 100, totalBytes: 812e6, downloadedBytes: 812e6, finishedAt: Date.now() - 600000, warning: "Video tersimpan tanpa subtitle: YouTube membatasi permintaan (HTTP 429)." }),
];

// Simulasi progress agar antrean terlihat hidup.
setInterval(() => {
  for (const j of jobs) {
    if (j.status !== "running" || !j.totalBytes) continue;
    j.downloadedBytes = Math.min(j.totalBytes, j.downloadedBytes + (j.speed ?? 0) * 0.5 * (0.7 + Math.random() * 0.6));
    j.progress = (j.downloadedBytes / j.totalBytes) * 100;
    j.eta = Math.max(0, Math.round((j.totalBytes - j.downloadedBytes) / (j.speed || 1)));
    if (j.progress >= 100) j.progress = 99.5;
    jobListeners.forEach((cb) => cb({ ...j }));
  }
}, 500);

function mockMarks(id: string): Marks {
  const d = videos.find((v) => v.id === id)?.duration ?? 600;
  return {
    chapters: ["Pembuka", "Persiapan", "Perjalanan dimulai", "Puncak", "Penutup"].map((title, i) => ({ title, start: Math.round((d * i * i) / 25) })),
    segments: [
      { start: d * 0.22, end: d * 0.3, category: "sponsor" },
      { start: d * 0.93, end: d, category: "outro" },
    ],
    checkedAt: Date.now(),
  };
}

let mockStorage = location.search.includes("hp=1")
  ? { dir: "/storage/emulated/0/Android/data/id.tontonanku.app/files/Movies/TontonanKu", safe: false, atRisk: 12 }
  : { dir: "/Users/kamu/Movies/TontonanKu", safe: true, atRisk: 0 };

const delay = (ms = 120) => new Promise((r) => setTimeout(r, ms));

const lanDemo = new URLSearchParams(location.search).get("lan");

export function createMockBackend(): Backend {
  const withCollections = (): Collection[] =>
    collections.map((c) => {
      const tree = descendantIds(collections as Collection[], c.id);
      const items = videos.filter((v) => v.collectionIds.some((id) => tree.has(id)));
      return { ...c, videoCount: items.length, coverPath: items[0]?.thumbnailPath ?? null };
    });

  return {
    async inspectUrl(url) {
      await delay(700);
      if (!/^https?:\/\/[^\s/]+\.[^\s]+/.test(url.trim())) {
        throw { kind: "invalid_url", message: "Alamat harus diawali dengan https://" };
      }
      if (url.includes("list=")) {
        const titles = [
          "Episode 1 — Awal Perjalanan",
          "Episode 2 — Menyusuri Pantai Selatan",
          "Episode 3 — Desa di Atas Awan",
          "Episode 4 — Pasar Terapung",
          "Episode 5 — Malam di Ujung Timur",
          "Episode 6 — Pulang",
        ];
        const entries = titles.map((title, i) => ({ id: `pl${i}`, title, url: `${url}#${i}`, duration: 600 + i * 137 }));
        return { entries, playlistTitle: "Jelajah Nusantara: Seri Lengkap", currentId: url.includes("v=") ? "pl2" : null, existingIds: ["pl0"], downloaded: { pl0: ["720p"] } as Record<string, string[]>, queued: {} };
      }
      const id = url.includes("mock0") ? "mock0" : crypto.randomUUID();
      return {
        entries: [{ id, title: id === "mock0" ? videos[0].title : "Video baru dari tautan", url, duration: 420, heights: [1080, 720, 480, 360, 240, 144] }],
        playlistTitle: null,
        currentId: null,
        existingIds: id === "mock0" ? [id] : [],
        downloaded: (id === "mock0" ? { mock0: ["1080p", "480p"] } : {}) as Record<string, string[]>,
        queued: {},
      };
    },
    async addDownloads(entries, qualities) {
      const qs = qualities.length ? qualities : [settings.defaultQuality];
      const added = entries.flatMap((e) => qs.map((q) => job({ url: e.url, videoId: e.id, title: e.title, quality: q })));
      jobs.push(...added);
      added.forEach((j) => jobListeners.forEach((cb) => cb(j)));
      return { added, skipped: [] };
    },
    async cancelAllDownloads() {
      const active = jobs.filter((j) => ["queued", "running", "processing"].includes(j.status));
      active.forEach((j) => {
        Object.assign(j, { status: "canceled", stage: "Dibatalkan", speed: null, eta: null });
        jobListeners.forEach((cb) => cb({ ...j }));
      });
      return active.length;
    },
    listDownloads: async () => jobs.map((j) => ({ ...j })),
    async cancelDownload(id) {
      const j = jobs.find((x) => x.id === id);
      if (j) Object.assign(j, { status: "canceled", stage: "Dibatalkan", speed: null, eta: null });
      if (j) jobListeners.forEach((cb) => cb({ ...j }));
    },
    async retryDownload(id) {
      const j = jobs.find((x) => x.id === id);
      if (j) Object.assign(j, { status: "queued", stage: "Menunggu giliran", error: null, progress: 0 });
      if (j) jobListeners.forEach((cb) => cb({ ...j }));
    },
    async resumeDownloads(ids) {
      const list = jobs.filter((j) => j.status === "paused" && (!ids.length || ids.includes(j.id)));
      for (const j of list) {
        Object.assign(j, { status: "queued", stage: "Menunggu giliran", force: true });
        jobListeners.forEach((cb) => cb({ ...j }));
      }
      return list.length;
    },
    wifiInfo: async () => ({
      status: { ssid: "Rumah", state: "wifi", restricted: settings.wifiAllowed.length > 0, allowed: true },
      saved: ["Kantor 5G", "Rumah", "HP Andi"],
      platform: "mac",
    }),
    wifiStatus: async () => ({ ssid: "Rumah", state: "wifi", restricted: false, allowed: true }),
    wifiRequestPermission: async () => {},
    onNetworkStatus: async () => () => {},
    async clearFinishedDownloads() {
      const removed = jobs.filter((j) => ["completed", "failed", "canceled"].includes(j.status)).map((j) => j.id);
      jobs = jobs.filter((j) => !removed.includes(j.id));
      removedListeners.forEach((cb) => cb(removed));
    },
    async listVideos(q) {
      await delay(40);
      let list = videos.slice();
      const s = q.search?.trim().toLowerCase();
      if (s) list = list.filter((v) => v.title.toLowerCase().includes(s) || v.channel.toLowerCase().includes(s));
      if (q.channel) list = list.filter((v) => v.channel === q.channel);
      if (q.favoritesOnly) list = list.filter((v) => v.favorite);
      if (q.collectionId != null) {
        const tree = descendantIds(collections as Collection[], q.collectionId);
        list = list.filter((v) => v.collectionIds.some((id) => tree.has(id)));
      }
      const sorters = {
        newest: (a: Video, b: Video) => b.downloadedAt - a.downloadedAt,
        title: (a: Video, b: Video) => a.title.localeCompare(b.title, "id"),
        duration: (a: Video, b: Video) => b.duration - a.duration,
        recently_played: (a: Video, b: Video) => (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0),
        manual: (a: Video, b: Video) => (manualOrder.get(a.id) ?? -1) - (manualOrder.get(b.id) ?? -1),
      };
      return list.sort(sorters[q.sort ?? "newest"]).map((v) => ({ ...v }));
    },
    async getVideo(id) {
      const v = videos.find((x) => x.id === id);
      if (!v) throw { kind: "not_found", message: "Video tidak ditemukan" };
      return { ...v };
    },
    listChannels: async () => [...new Set(videos.map((v) => v.channel))].sort((a, b) => a.localeCompare(b, "id")),
    async setFavorite(id, favorite) {
      const v = videos.find((x) => x.id === id);
      if (v) v.favorite = favorite;
    },
    async savePosition(id, position) {
      const v = videos.find((x) => x.id === id);
      if (v) Object.assign(v, { lastPosition: position, lastPlayedAt: Date.now() });
    },
    async deleteVideoFile(id, label) {
      const v = videos.find((x) => x.id === id);
      if (v) v.files = v.files.filter((f) => f.label !== label);
      libListeners.forEach((cb) => cb());
    },
    async availableHeights(id) {
      return videos.find((x) => x.id === id)?.availableHeights ?? [];
    },
    async inspectVideo(id) {
      await delay(300);
      const v = videos.find((x) => x.id === id);
      if (!v) throw { kind: "not_found", message: "Video tidak ditemukan" };
      const files = v.files.map((f, i) => ({
        label: f.label,
        kind: "media" as const,
        path: `/Users/kamu/Movies/TontonanKu/${v.channel}/${v.title} [${v.id}]${i ? ` ${f.label}` : ""}.mp4`,
        exists: true,
        size: f.filesize,
        modified: f.createdAt,
        container: "QuickTime / MOV",
        duration: v.duration,
        bitrate: Math.round((f.filesize * 8) / v.duration),
        video: f.height
          ? { codec: "H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10", profile: "High", width: f.width, height: f.height, fps: 29.97, bitrate: Math.round((f.filesize * 7.4) / v.duration), pixFmt: "yuv420p", sampleRate: null, channels: null, channelLayout: null, language: null }
          : null,
        audio: { codec: "AAC (Advanced Audio Coding)", profile: "LC", width: null, height: null, fps: null, bitrate: 128000, pixFmt: null, sampleRate: 44100, channels: 2, channelLayout: "stereo", language: "und" },
        primary: i === 0,
      }));
      const extras = [
        { label: "Thumbnail", kind: "thumbnail" as const, path: `/Users/kamu/Movies/TontonanKu/${v.channel}/${v.title} [${v.id}].jpg`, exists: true, size: 84_211, modified: v.downloadedAt, container: null, duration: null, bitrate: null, video: null, audio: null, primary: false },
        ...v.subtitles.map((s) => ({ label: s.lang, kind: "subtitle" as const, path: `/Users/kamu/Movies/TontonanKu/${v.channel}/${v.title} [${v.id}].${s.lang}.vtt`, exists: true, size: 41_022, modified: v.downloadedAt, container: null, duration: null, bitrate: null, video: null, audio: null, primary: false })),
      ];
      return { videoId: id, files, extras, totalSize: [...files, ...extras].reduce((s, f) => s + f.size, 0), folder: `/Users/kamu/Movies/TontonanKu/${v.channel}`, probed: true };
    },
    revealFile: async () => {},
    async subtitleOptions() {
      return [
        { lang: "en", name: "English", auto: false },
        { lang: "en-orig", name: "English (Original)", auto: true },
        { lang: "id", name: "Indonesian", auto: true },
        { lang: "ja", name: "Japanese", auto: true },
      ];
    },
    async downloadSubtitles(id, langs) {
      await delay(900);
      const v = videos.find((x) => x.id === id);
      if (!v) throw { kind: "not_found", message: "Video tidak ditemukan" };
      for (const l of langs.split(",")) if (!v.subtitles.some((s) => s.lang === l)) v.subtitles.push({ lang: l, path: "" });
      return v.subtitles;
    },
    listSubtitleJobs: async () => subtitleJobs.map((j) => ({ ...j })),
    async retrySubtitleJob(id, langs) {
      subtitleJobs = subtitleJobs.filter((j) => !(j.videoId === id && j.langs === langs));
      subListeners.forEach((cb) => cb());
    },
    async removeSubtitleJob(id, langs) {
      subtitleJobs = subtitleJobs.filter((j) => !(j.videoId === id && j.langs === langs));
      subListeners.forEach((cb) => cb());
    },
    toolsStatus: async () => ({
      ready: true,
      installing: false,
      folder: "/Users/kamu/Library/Application Support/id.tontonanku.app/bin",
      tools: [
        { name: "yt-dlp", label: "yt-dlp (pengunduh video)", ready: true },
        { name: "ffmpeg", label: "ffmpeg (penggabung video dan audio)", ready: true },
        { name: "ffprobe", label: "ffprobe (pembaca detail berkas)", ready: true },
        { name: "deno", label: "Deno (dibutuhkan YouTube)", ready: true },
      ],
    }),
    async installTools() {
      await delay(500);
      return this.toolsStatus();
    },
    checkAppUpdate: async () => ({
      current: "0.1.2",
      latest: "0.2.0",
      available: true,
      notes: "- Pemutar mini dan putar di latar belakang\n- Pilih dan unduh beberapa resolusi\n- Antrean subtitle",
      publishedAt: new Date().toISOString(),
      assetName: "TontonanKu_0.2.0_aarch64.dmg",
      assetSize: 41_500_000,
      pageUrl: "https://github.com/Arunevi/tontonanku/releases/latest",
      installable: true,
    }),
    async installAppUpdate() {
      throw { kind: "other", message: "Pembaruan hanya bisa dipasang di aplikasi desktop." };
    },
    openReleasePage: async () => {},
    async deleteVideo(id) {
      videos = videos.filter((v) => v.id !== id);
      libListeners.forEach((cb) => cb());
    },
    listCollections: async () => withCollections(),
    async createCollection(name, parentId) {
      const id = Math.max(0, ...collections.map((c) => c.id)) + 1;
      collections.unshift({ id, name, createdAt: Date.now(), parentId: parentId ?? null });
      return id;
    },
    async moveCollection(id, parentId) {
      const c = collections.find((x) => x.id === id);
      if (c) c.parentId = parentId;
    },
    async renameCollection(id, name) {
      const c = collections.find((x) => x.id === id);
      if (c) c.name = name;
    },
    async deleteCollection(id) {
      const gone = collections.find((c) => c.id === id);
      collections.forEach((c) => c.parentId === id && (c.parentId = gone?.parentId ?? null));
      collections = collections.filter((c) => c.id !== id);
      videos.forEach((v) => (v.collectionIds = v.collectionIds.filter((x) => x !== id)));
    },
    async reorderVideos(ids) {
      const all = [...videos].sort((a, b) => (manualOrder.get(a.id) ?? -1) - (manualOrder.get(b.id) ?? -1)).map((v) => v.id);
      const wanted = new Set(ids);
      let i = 0;
      all.map((id) => (wanted.has(id) ? ids[i++] : id)).forEach((id, n) => manualOrder.set(id, n));
    },
    async reorderCollection(_cid, ids) {
      await this.reorderVideos(ids);
    },
    async setInCollection(cid, vid, present) {
      const v = videos.find((x) => x.id === vid);
      if (!v) return;
      v.collectionIds = present ? [...new Set([...v.collectionIds, cid])] : v.collectionIds.filter((x) => x !== cid);
    },
    getSettings: async () => ({ ...settings }),
    async updateSettings(s) {
      settings = { ...s, maxParallel: Math.min(6, Math.max(1, s.maxParallel)) };
      return { ...settings };
    },
    toolInfo: async () => ({ ytdlpVersion: "2026.12.01", ffmpegFound: true, denoFound: true }),
    async updateYtdlp() {
      await delay(1200);
      return "yt-dlp sudah versi terbaru (2026.12.01).";
    },
    pickFolder: async () => null,
    setFullscreen: async (on) => {
      if (on) await document.documentElement.requestFullscreen?.();
      else if (document.fullscreenElement) await document.exitFullscreen();
    },
    isFullscreen: async () => !!document.fullscreenElement,
    fileSrc: (p) => (p && (p.startsWith("data:") || p.startsWith("blob:")) ? p : undefined),
    onJob: async (cb) => (jobListeners.add(cb), () => jobListeners.delete(cb)),
    onJobsRemoved: async (cb) => (removedListeners.add(cb), () => removedListeners.delete(cb)),
    onLibraryChanged: async (cb) => (libListeners.add(cb), () => libListeners.delete(cb)),
    onSubtitlesChanged: async (cb) => (subListeners.add(cb), () => subListeners.delete(cb)),
    onUpdateProgress: async () => () => {},
    onToolsProgress: async () => () => {},

    async renameVideo(id, title) {
      const v = videos.find((x) => x.id === id);
      if (!v) throw { kind: "not_found", message: "Video tidak ditemukan" };
      v.title = title;
      libListeners.forEach((cb) => cb());
      return { ...v };
    },
    pickMediaFiles: async () => null,
    importFiles: async () => ({ added: [], skipped: [] }),
    async storageOverview() {
      await delay(250);
      const list = videos.map((v) => ({
        id: v.id,
        title: v.title,
        channel: v.channel,
        thumbnailPath: v.thumbnailPath,
        duration: v.duration,
        downloadedAt: v.downloadedAt,
        lastPlayedAt: v.lastPlayedAt,
        watched: v.duration ? v.lastPosition / v.duration : 0,
        favorite: v.favorite,
        external: false,
        files: v.files.map((f) => ({ label: f.label, path: v.filePath, size: f.filesize, exists: true })),
        extrasSize: 120_000,
        totalSize: v.files.reduce((s, f) => s + f.filesize, 0) + 120_000,
      }));
      list.sort((a, b) => b.totalSize - a.totalSize);
      const librarySize = list.reduce((s, v) => s + v.totalSize, 0);
      return {
        downloadDir: "/Users/kamu/Movies/TontonanKu",
        diskTotal: 500e9,
        diskFree: 128e9,
        librarySize,
        videos: list,
        orphans: [
          { path: "/Users/kamu/Movies/TontonanKu/Kode Santai/Belajar Rust [abc].f137.mp4.part", name: "Belajar Rust [abc].f137.mp4.part", size: 412_000_000, modified: now - DAY, partial: true },
        ],
        orphansSize: 412_000_000,
      };
    },
    deleteOrphanFiles: async () => 0,
    onImportProgress: async () => () => {},
    convertVideo: async (id) => {
      const v = videos.find((x) => x.id === id);
      if (!v) throw new Error("tidak ada");
      return v;
    },
    onConvertProgress: async () => () => {},
    onFileDrop: async () => () => {},

    listSubscriptions: async () => [
      { id: 1, url: "https://www.youtube.com/@kodesantai/videos", title: "Kode Santai", kind: "channel", quality: "1080p", autoDownload: true, createdAt: now - 9 * DAY, lastCheckedAt: now - 3600000, lastError: null, newCount: 0, itemCount: 30 },
      { id: 2, url: "https://www.youtube.com/playlist?list=PLmock", title: "Resep Harian", kind: "playlist", quality: "720p", autoDownload: false, createdAt: now - 4 * DAY, lastCheckedAt: now - 7200000, lastError: null, newCount: 2, itemCount: 48 },
    ],
    addSubscription: async () => {
      throw { kind: "other", message: "Langganan hanya bisa di aplikasi desktop." };
    },
    updateSubscription: async () => {},
    deleteSubscription: async () => {},
    checkSubscriptions: async () => (await delay(800), 0),
    subscriptionItems: async (id) =>
      id === 2
        ? [
            { subscriptionId: 2, videoId: "n1", title: "Sambal Matah Bali dalam 5 Menit", url: "https://youtu.be/n1", duration: 412, status: "new", firstSeenAt: now - 3600000, downloaded: false },
            { subscriptionId: 2, videoId: "n2", title: "Nasi Goreng Kampung", url: "https://youtu.be/n2", duration: 615, status: "new", firstSeenAt: now - 7200000, downloaded: false },
          ]
        : [],
    downloadSubscriptionItem: async () => {},
    skipSubscriptionItem: async () => {},
    onSubscriptionsChanged: async () => () => {},

    readClipboard: () => navigator.clipboard.readText(),
    takeShared: async () => "",
    askNotifications: async () => {},
    playerState: async () => false,
    enterPip: async () => {},
    videoMarks: async (id) => mockMarks(id),
    refreshVideoMarks: async (id) => (await delay(300), mockMarks(id)),
    // `?hp=1` meniru HP Android yang belum memakai folder aman; `?pulih=1` meniru pasang ulang.
    storageLocation: async () => mockStorage,
    useSafeStorage: async (ask) => {
      if (ask) mockStorage = { dir: "/storage/emulated/0/Movies/TontonanKu", safe: true, atRisk: 0 };
      return mockStorage;
    },
    onStorageMove: async () => () => {},
    backupNow: async () => true,
    backupFound: async () =>
      location.search.includes("pulih=1")
        ? { createdAt: Date.now() - 3 * 3600_000, device: "Samsung SM-A556E", videos: 48, present: 46, collections: 5 }
        : null,
    backupRestoreFound: async () => (await delay(500), { videos: 46, missing: 2, collections: 5, subscriptions: 3 }),
    backupDismissFound: async () => {},
    backupExport: async () => true,
    backupImport: async () => ({ videos: 46, missing: 2, collections: 5, subscriptions: 3 }),
    backupMissing: async () => (location.search.includes("hilang=1") || location.search.includes("pulih=1") ? { total: 2, downloadable: 2 } : { total: 0, downloadable: 0 }),
    backupDownloadMissing: async () => 2,
    backupForgetMissing: async () => {},

    // `?lan=blocked|offline|failed|kosong` meniru perangkat yang tidak menemukan siapa pun.
    lanStatus: async () => ({
      running: settings.lanEnabled,
      state: !settings.lanEnabled ? "off" : lanDemo && lanDemo !== "kosong" ? (lanDemo as "blocked") : "ready",
      error: lanDemo === "failed" ? "Port 47391 sedang dipakai aplikasi lain (Address already in use)." : null,
      os: new URLSearchParams(location.search).get("os") ?? "macos",
      deviceName: settings.deviceName,
      port: 47390,
      peers: settings.lanEnabled && !lanDemo
        ? [
            { id: "p1", name: "Laptop Kantor", ip: "192.168.1.20", port: 47390, os: "windows", shareVersion: 2 },
            { id: "p2", name: "HP Fajar", ip: "192.168.1.31", port: 47390, os: "android", shareVersion: 2 },
          ]
        : [],
    }),
    lanSearch: async () => {},
    lanPermission: async () => true,
    lanOpenSettings: async () => {},
    lanShare: async (_peer, ids) => (await delay(400), { count: ids.length || 3, skipped: 0 }),
    lanAcceptOffer: async () => {},
    lanDeclineOffer: async () => {},
    partyStart: async () => ({ partyId: "mock", members: [], failed: [] }),
    partyUpdate: async () => {},
    partyEnd: async () => {},
    partyJoin: async () => {},
    partyPoll: async () => null,
    partyControl: async () => {},
    partyLeave: async () => {},
    onPeers: async () => () => {},
    onLanStatus: async () => () => {},
    onOffer: async () => () => {},
    onTransfer: async () => () => {},
    onPartyInvite: async () => () => {},
    onPartyControl: async () => () => {},
    onPartyMembers: async () => () => {},
  };
}
