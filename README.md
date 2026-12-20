# TontonanKu

Aplikasi desktop untuk mengunduh video (YouTube dan situs lain yang didukung yt-dlp) ke penyimpanan lokal, lalu menontonnya kapan saja **tanpa internet** lewat galeri bergaya aplikasi streaming.

> Hanya untuk pemakaian pribadi. Hormati hak cipta dan ketentuan layanan pembuat konten.

![Galeri](docs/screenshots/galeri.png)

| Unduh | Koleksi |
| --- | --- |
| ![Unduh](docs/screenshots/unduh.png) | ![Koleksi](docs/screenshots/koleksi.png) |
| **Pengaturan** | **Mode terang** |
| ![Pengaturan](docs/screenshots/pengaturan.png) | ![Mode terang](docs/screenshots/galeri-terang.png) |

## Fitur

- **Unduh**: tempel URL video atau playlist (untuk playlist muncul pilihan: video ini saja, semua, atau pilih sendiri), pilih kualitas (Terbaik / 1080p / 720p / Audio saja), antrean dengan progress bar, kecepatan, sisa waktu, tombol batal, batalkan semua, dan coba lagi. Video yang sudah ada otomatis dilewati.
- **Galeri**: grid thumbnail responsif, preview tanpa suara saat kursor diarahkan, cari (`/`), filter kanal/favorit/koleksi, urutkan (terbaru, judul, durasi, terakhir ditonton), banner "Lanjutkan menonton".
- **Pemutar**: lanjut dari posisi terakhir, subtitle (Indonesia/Inggris bila tersedia), putar berikutnya otomatis dengan hitung mundur.
- **Koleksi & favorit**: playlist buatan sendiri, tombol hati di setiap video.
- **Pengaturan**: folder penyimpanan, kualitas default, jumlah unduhan paralel (1–6), tombol perbarui yt-dlp, mode gelap/terang.
- **Offline**: font, ikon, thumbnail, dan subtitle semuanya lokal. Satu-satunya akses internet adalah proses yt-dlp saat mengunduh.

### Pintasan pemutar

| Tombol | Aksi |
| --- | --- |
| `Spasi` / `K` | Putar / jeda |
| `←` / `→` | Mundur / maju 10 detik (`Shift` = 30 detik) |
| `↑` / `↓` | Volume |
| `F` | Layar penuh |
| `M` | Bisukan |
| `C` | Subtitle nyala/mati |
| `N` | Video berikutnya |
| `Esc` | Keluar layar penuh / kembali ke galeri |

## Stack

- **Tauri 2** (Rust) + **Svelte 5** (runes) + **TypeScript** + **Tailwind CSS 4** (Vite).
- **yt-dlp**, **ffmpeg/ffprobe**, dan **Deno** sebagai [sidecar Tauri](https://v2.tauri.app/develop/sidecar/). Deno dibutuhkan yt-dlp untuk memecahkan tantangan JavaScript YouTube.
- **SQLite** lewat `rusqlite` (bundled) untuk metadata: judul, kanal, durasi, resolusi, ukuran, path berkas, thumbnail lokal, subtitle, tanggal unduh, posisi terakhir, favorit, koleksi.

```
src/                     Frontend Svelte
  App.svelte             Kerangka + routing sederhana
  lib/api.ts             Pembungkus invoke (+ backend tiruan di browser)
  lib/mock.ts            Data contoh untuk `npm run dev` tanpa Tauri
  lib/store.svelte.ts    State global (rune)
  lib/pages/             Galeri, Unduh, Koleksi, Pengaturan, Pemutar
  lib/components/        Kartu video, modal, toast, dsb.
src-tauri/src/
  lib.rs                 Setup aplikasi, plugin, registrasi command
  commands.rs            Semua #[tauri::command]
  db.rs                  Skema SQLite, migrasi, query (+ tes)
  downloader/mod.rs      Antrean, paralelisme, batal/coba lagi, event progress
  downloader/ytdlp.rs    Argumen yt-dlp, parsing progress, klasifikasi error (+ tes)
  library.rs             Izin asset protocol, hapus berkas
  error.rs               AppError → { kind, message } untuk UI
scripts/
  fetch-sidecars.sh      Unduh binary sidecar otomatis
  screenshots.mjs        Ambil screenshot UI (Playwright, backend tiruan)
```

## Persiapan (macOS)

1. **Xcode Command Line Tools**
   ```bash
   xcode-select --install
   ```
2. **Rust** (stable ≥ 1.80)
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```
3. **Node.js 20+** (mis. `brew install node`).
4. **Dependensi JavaScript**
   ```bash
   npm install
   ```
5. **Binary sidecar** (yt-dlp, ffmpeg, ffprobe, deno)
   ```bash
   npm run sidecars
   ```
   Script mendeteksi target mesin (`rustc -vV`) dan menaruh berkas di `src-tauri/binaries/` dengan nama seperti `yt-dlp-aarch64-apple-darwin`. Sumbernya:
   - yt-dlp: [github.com/yt-dlp/yt-dlp/releases](https://github.com/yt-dlp/yt-dlp/releases) (`yt-dlp_macos`, universal)
   - ffmpeg & ffprobe: [github.com/eugeneware/ffmpeg-static/releases](https://github.com/eugeneware/ffmpeg-static/releases) (static build). Jika gagal, script memakai `ffmpeg` dari sistem (`brew install ffmpeg`).
   - Deno: [github.com/denoland/deno/releases](https://github.com/denoland/deno/releases)

   Ingin mengambil manual? Unduh keempat binary di atas, beri nama `<nama>-<target-triple>` (contoh `ffmpeg-aarch64-apple-darwin`), taruh di `src-tauri/binaries/`, lalu `chmod +x`.

## Menjalankan

```bash
npm run tauri dev      # aplikasi desktop dengan hot reload
npm run dev            # hanya UI di browser (http://localhost:1420) memakai data tiruan
```

Data aplikasi (database) ada di `~/Library/Application Support/id.tontonanku.app/tontonanku.db`. Video tersimpan di `~/Movies/TontonanKu/<kanal>/<judul> [<id>].mp4` (bisa diganti di Pengaturan).

## Build untuk macOS

```bash
# Apple Silicon (default mesin)
npm run tauri build

# Intel
rustup target add x86_64-apple-darwin
bash scripts/fetch-sidecars.sh --target x86_64-apple-darwin
npm run tauri build -- --target x86_64-apple-darwin

# Universal (Apple Silicon + Intel)
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash scripts/fetch-sidecars.sh --target universal-apple-darwin
npm run tauri build -- --target universal-apple-darwin
```

Build terpisah per arsitektur menghasilkan `.dmg` sekitar separuh ukuran build universal, karena setiap sidecar hanya berisi satu arsitektur.

### Lewat GitHub Actions

Workflow `.github/workflows/build-macos.yml` membuat `.dmg` Apple Silicon dan Intel di setiap PR dan push ke `main` (unduh dari tab **Actions → artifact**). Saat ada push ke `main` dan versi di `src-tauri/tauri.conf.json` belum punya tag, workflow otomatis menerbitkan **GitHub Release** `v<versi>` berisi kedua `.dmg`. Jadi untuk rilis baru cukup naikkan versi (juga di `package.json` dan `Cargo.toml`). Push tag `v*` manual juga didukung.

Hasil build lokal ada di `src-tauri/target/<target>/release/bundle/` (`.app` dan `.dmg`). Build tanpa sertifikat Developer ID akan ditandatangani ad-hoc; saat pertama dibuka, klik kanan → **Buka** atau jalankan `xattr -dr com.apple.quarantine /Applications/TontonanKu.app`.

## Pemeriksaan

```bash
npm run check                          # svelte-check (TypeScript)
npm run build                          # build frontend
cd src-tauri && cargo check && cargo test
```

Screenshot di README dibuat dari backend tiruan:

```bash
npm run build && npx vite preview --port 4173 &
npm run screenshots
```

## Catatan teknis

- **Format video**: yt-dlp diminta mengutamakan H.264 + AAC dalam MP4 (`-S vcodec:h264,res,acodec:aac`) karena itulah yang pasti bisa diputar WKWebView. Akibatnya "Terbaik" biasanya maksimal 1080p di YouTube (resolusi di atasnya hanya tersedia dalam VP9/AV1).
- **Progress**: yt-dlp dijalankan dengan `--newline --progress-template` khusus; Rust membaca stdout baris per baris dan mengirim event `download://job` (dibatasi ±5 kali/detik) ke UI.
- **Error**: stderr yt-dlp diklasifikasikan menjadi `invalid_url`, `disk_full`, `ytdlp` (video privat/tidak tersedia, tidak ada koneksi, format tidak ada, dsb.). Ruang disk juga dicek sebelum mulai (minimal 300 MB).
- **Pembaruan yt-dlp**: saat pertama dipakai, yt-dlp bawaan disalin ke `~/Library/Application Support/id.tontonanku.app/bin/`. Tombol di Pengaturan menjalankan `yt-dlp -U` pada salinan itu, jadi bundle `.app` tidak diubah.
- **Penandatanganan**: build ditandatangani ad-hoc tanpa hardened runtime. yt-dlp_macos adalah binary PyInstaller yang memuat Python.framework milik tim lain, dan hardened runtime akan menolaknya ("different Team IDs").
- **Akses berkas**: video diputar lewat asset protocol Tauri; folder unduhan didaftarkan ke scope saat aplikasi mulai dan saat folder diganti.
