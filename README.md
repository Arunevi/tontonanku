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

- **Unduh**: tempel URL video atau playlist (untuk playlist muncul pilihan: video ini saja, semua, atau pilih sendiri), pilih satu atau beberapa kualitas sekaligus (Terbaik / 1080p / 720p / 480p / 360p / Audio saja). Untuk video tunggal muncul daftar resolusi yang benar-benar tersedia di sumber, termasuk tanda resolusi yang sudah ada, jadi tautan yang sama bisa diunduh lagi dalam resolusi lain. Antrean dengan progress bar, kecepatan, sisa waktu, batal, batalkan semua, dan coba lagi. **Riwayat antrean tersimpan** dan tetap ada setelah aplikasi ditutup.
- **Galeri**: grid thumbnail responsif, preview tanpa suara saat kursor diarahkan, cari (`/`), filter kanal/favorit/koleksi, urutkan (terbaru, judul, durasi, terakhir ditonton), banner "Lanjutkan menonton".
- **Pemutar**: lanjut dari posisi terakhir, putar berikutnya otomatis dengan hitung mundur, pilih resolusi (resolusi yang belum diunduh tampil abu-abu dengan ikon unduh), Picture in Picture, dan **putar di latar belakang**: kembali ke galeri atau buka menu lain dan video/musik tetap jalan di pemutar mini. Tombol media keyboard dan Now Playing macOS ikut mengendalikan pemutar.
- **Subtitle** bergaya YouTube: subtitle otomatis YouTube dirapikan agar tidak dobel, bahasa lain bisa diunduh dari menu subtitle di pemutar. Subtitle yang gagal saat mengunduh (mis. HTTP 429) masuk **antrean subtitle** dan dicoba lagi otomatis, atau bisa dicoba manual.
- **Detail berkas**: ukuran tiap berkas, resolusi, codec, bitrate, frame rate, audio, lokasi di disk (buka di Finder/Explorer), dan hapus satu resolusi tanpa menghapus videonya.
- **Pembaruan aplikasi**: cek rilis terbaru di GitHub Releases (otomatis sekali sehari) dan perbarui langsung dari Pengaturan.
- **Koleksi & favorit**: playlist buatan sendiri yang bisa bertingkat (mis. Musik → nama band → album). Membuka koleksi induk menampilkan semua video di dalamnya termasuk subkoleksi; subkoleksi dibuka lewat pohon koleksi di menu kiri. Tombol hati di setiap video.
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
| `P` | Picture in Picture |
| `I` | Detail berkas |
| `Esc` | Keluar layar penuh / kembali ke galeri (tetap diputar di pemutar mini) |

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

## Build untuk Windows

```powershell
npm install
bash scripts/fetch-sidecars.sh --target x86_64-pc-windows-msvc   # lewat Git Bash
npm run tauri build -- --bundles nsis
```

Hasilnya `src-tauri/target/release/bundle/nsis/TontonanKu_<versi>_x64-setup.exe`. Penginstal memasang ke profil pengguna (tanpa admin), jadi pembaruan dari dalam aplikasi bisa berjalan.

### Lewat GitHub Actions

Workflow `.github/workflows/build.yml` membuat `.dmg` Apple Silicon dan Intel serta penginstal Windows (`-setup.exe`) di setiap PR dan push ke `main` (unduh dari tab **Actions → artifact**). DMG dikompres ulang dengan LZMA (ULMO) agar unduhan lebih kecil. Saat ada push ke `main` dan versi di `src-tauri/tauri.conf.json` belum punya tag, workflow otomatis menerbitkan **GitHub Release** `v<versi>` berisi ketiga berkas. Menu **Pengaturan → Pembaruan aplikasi** membaca rilis terbaru ini. Jadi untuk rilis baru cukup naikkan versi (juga di `package.json` dan `Cargo.toml`). Push tag `v*` manual juga didukung.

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
- **Panic**: profil rilis memakai `panic = "unwind"`. Dengan `abort`, exception Objective-C dari WebKit saat permintaan video dibatalkan (pindah video, PiP, seek) membuat aplikasi langsung tertutup.
- **Banyak resolusi**: tabel `video_files` menyimpan semua berkas per video. Resolusi tambahan diberi akhiran nama (`judul [id] 720p.mp4`) dan tidak mengunduh ulang thumbnail/subtitle. Dua kualitas dari video yang sama diunduh bergiliran.
- **Pembaruan aplikasi**: memakai API GitHub Releases dan `curl` bawaan sistem (tanpa kunci tanda tangan updater Tauri). Di macOS, DMG dipasang menggantikan `.app` lalu aplikasi dibuka ulang; di Windows, penginstal NSIS dijalankan.
