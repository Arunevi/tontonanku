# TontonanKu

_Tetap jalan walau offline._

Aplikasi desktop untuk mengunduh video (YouTube dan situs lain yang didukung yt-dlp) ke penyimpanan lokal, lalu menontonnya kapan saja **tanpa internet** lewat galeri bergaya aplikasi streaming.

> Hanya untuk pemakaian pribadi. Hormati hak cipta dan ketentuan layanan pembuat konten.

![Galeri](docs/screenshots/galeri.png)

| Unduh | Koleksi |
| --- | --- |
| ![Unduh](docs/screenshots/unduh.png) | ![Koleksi](docs/screenshots/koleksi.png) |
| **Pengaturan** | **Mode terang** |
| ![Pengaturan](docs/screenshots/pengaturan.png) | ![Mode terang](docs/screenshots/galeri-terang.png) |

## Fitur

- **Unduh**: tempel URL video atau playlist (untuk playlist muncul pilihan: video ini saja, semua, atau pilih sendiri), pilih satu atau beberapa kualitas sekaligus (Terbaik / 4K / 1440p / 1080p / 720p / 480p / 360p / Audio saja). Untuk video tunggal muncul daftar resolusi yang benar-benar tersedia di sumber, termasuk tanda resolusi yang sudah ada, jadi tautan yang sama bisa diunduh lagi dalam resolusi lain. Antrean dengan progress bar, kecepatan, sisa waktu, batal, batalkan semua, dan coba lagi. **Riwayat antrean tersimpan** dan tetap ada setelah aplikasi ditutup.
- **Galeri**: grid thumbnail responsif, preview tanpa suara saat kursor diarahkan, cari (`/`), filter kanal/favorit/koleksi, urutkan (terbaru, judul, durasi, terakhir ditonton), banner "Lanjutkan menonton".
- **Pemutar**: lanjut dari posisi terakhir, putar berikutnya otomatis dengan hitung mundur, pilih resolusi (resolusi yang belum diunduh tampil abu-abu dengan ikon unduh), Picture in Picture, dan **putar di latar belakang**: kembali ke galeri atau buka menu lain dan video/musik tetap jalan di pemutar mini. Tombol media keyboard dan Now Playing macOS ikut mengendalikan pemutar.
- **Subtitle** bergaya YouTube: subtitle otomatis YouTube dirapikan agar tidak dobel, bahasa lain bisa diunduh dari menu subtitle di pemutar. Subtitle yang gagal saat mengunduh (mis. HTTP 429) masuk **antrean subtitle** dan dicoba lagi otomatis, atau bisa dicoba manual.
- **Thumbnail untuk semua video**: bila situs tidak memberi gambar (atau gagal diunduh), thumbnail dibuat dari bingkai video dengan ffmpeg. Video lama tanpa thumbnail dilengkapi otomatis di latar belakang. Musik memakai sampul album yang tertanam, bila ada.
- **MKV dan format lain**: MKV, AVI, WMV, FLV, TS, MPG dan sejenisnya (hasil unduhan maupun impor) diubah ke MP4 agar bisa diputar. Bila isinya sudah cocok (H.264/HEVC/VP9 + AAC/MP3) cukup dibungkus ulang tanpa menurunkan kualitas; bila tidak (mis. H.264 10-bit, FLAC, DTS), gambar diubah ke H.264 dan/atau suara ke AAC. Subtitle teks di dalam MKV dikeluarkan jadi subtitle biasa. Berkas lama yang gagal diputar punya tombol "Ubah ke MP4" di pemutar.
- **Unduh hanya di Wi-Fi pilihan**: di Pengaturan, centang Wi-Fi tersimpan yang boleh dipakai mengunduh (tidak ada yang dicentang = semua jaringan boleh). Di Wi-Fi lain, unduhan baru menanyakan "Tetap unduh?", dan semua unduhan termasuk langganan dijeda sampai dilanjutkan manual; begitu kembali ke Wi-Fi pilihan, semuanya lanjut sendiri. macOS dan Windows 11 terbaru hanya memberi tahu nama Wi-Fi bila izin lokasi diberikan; tanpa izin itu unduhan tidak dijeda.
- **Detail berkas**: ukuran tiap berkas, resolusi, codec, bitrate, frame rate, audio, lokasi di disk (buka di Finder/Explorer), dan hapus satu resolusi tanpa menghapus videonya.
- **Halaman tonton**: klik video membuka halaman tonton seperti YouTube, dengan daftar video lain di samping. Tombol layar penuh (F) untuk menonton tanpa gangguan. Tombol Perkecil menyimpan pemutar di menu kiri bagian bawah sambil tetap berputar. Video di bawah 10 menit yang pernah ditonton diputar dari awal (dengan tawaran "Lanjutkan"); yang lebih panjang langsung dilanjutkan (dengan tawaran "Mulai dari awal"). Putar berikutnya otomatis dan Ulangi semua diatur langsung dari kontrol pemutar.
- **Slideshow sorotan** di atas Galeri, Favorit dan koleksi: video yang sedang ditonton, terbaru dan baru ditonton bergantian seperti Netflix.
- **Drag**: seret video untuk mengatur urutan (pilihan urutan "Urutan saya"), atau seret ke koleksi di menu kiri untuk memasukkannya.
- **Kirim ke perangkat lain dan nonton bareng** di Wi-Fi yang sama (nyalakan "Berbagi di jaringan lokal" di Pengaturan). Perangkat dicari lewat siaran UDP, dan bila router membuangnya, tiap alamat di jaringan disapa langsung. Bila sistem menahan izinnya (Jaringan Lokal di macOS 15+, perangkat di sekitar di Android 17+), aplikasi menyebutkannya beserta tombol ke pengaturannya.
- **Pembaruan aplikasi**: cek rilis terbaru di GitHub Releases setiap aplikasi dibuka, lalu perbarui dari tombol di bawah menu kiri atau dari Pengaturan. Versi aplikasi tertulis di paling bawah menu.
- **Bab dan lompati sponsor**: bab video tampil sebagai celah di bilah waktu dan daftar di menu pemutar. Bagian sponsor di video YouTube dilompati otomatis (bisa dibatalkan saat itu juga); jenis lain seperti intro atau ajakan subscribe dinyalakan di Pengaturan → Pemutar. Penandanya dari [SponsorBlock](https://sponsor.ajay.app) (data berlisensi CC BY-NC-SA 4.0) dan disimpan supaya berlaku offline.
- **Tampilan HP**: navigasi lewat navbar bawah (Galeri, Koleksi, Unduh, Langganan, Lainnya). Favorit, Penyimpanan, Pengaturan, mode gelap dan pembaruan ada di Lainnya. Pemutar yang diperkecil menjadi bilah di atas navbar.
- **Android: bagikan ke TontonanKu**: di YouTube tekan Bagikan → TontonanKu, video langsung diunduh dengan kualitas default. Playlist ditanyakan dulu isinya.
- **Android: pemutar di latar dan PiP**: video tetap jalan saat layar terkunci, dengan tombol di layar kunci dan notifikasi. Saat aplikasi ditinggalkan, video mengecil jadi Picture in Picture (bisa dimatikan di pengaturan pemutar, lalu suaranya saja yang jalan). Ketuk dua kali di kanan atau kiri video untuk maju atau mundur 10 detik.
- **Android: unduhan di latar**: unduhan dan kiriman tetap jalan saat layar mati, dengan progres di notifikasi. Android 15 ke atas membatasinya sekitar 6 jam per hari.
- **yt-dlp selalu baru**: diperiksa sekali sehari. Bila YouTube menolak unduhan (HTTP 403), yt-dlp diperbarui ke versi harian dan unduhannya diulang otomatis.
- **Cadangkan dan pulihkan**: koleksi, favorit, posisi tonton, dan langganan dicadangkan otomatis ke folder video (`.tontonanku/cadangan.json`). Setelah pasang ulang, pustaka lama langsung ditawarkan untuk dipulihkan. Bisa juga disimpan ke berkas sendiri dari Pengaturan → Cadangan untuk pindah perangkat.
- **Android: video aman dari copot pasang**: dengan izin akses berkas, video disimpan di `Movies/TontonanKu`, bukan di folder aplikasi yang ikut terhapus. Pembaruan APK diunduh dan dipasang dari dalam aplikasi; selama APK belum ditandatangani kunci tetap (`scripts/kunci-android.sh`), versi lama masih harus dicopot dulu.
- **Koleksi & favorit**: playlist buatan sendiri yang bisa bertingkat (mis. Musik → nama band → album). Membuka koleksi induk menampilkan semua video di dalamnya termasuk subkoleksi; subkoleksi dibuka lewat pohon koleksi di menu kiri (di HP: dari halaman koleksi induknya). Tombol hati di setiap video.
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
- **yt-dlp**, **ffmpeg/ffprobe**, dan **Deno** tidak ikut di penginstal (supaya kecil). Saat aplikasi pertama kali dibuka, alat ini diunduh otomatis dari rilis resminya di GitHub ke folder data aplikasi, dengan progres yang terlihat dan tombol coba lagi bila offline. Deno dibutuhkan yt-dlp untuk memecahkan tantangan JavaScript YouTube.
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
  downloader/subtitles.rs Antrean subtitle dan unduh ulang
  library.rs             Izin asset protocol, hapus berkas, inspeksi (ffprobe)
  tools.rs               Unduh alat (yt-dlp, ffmpeg, Deno) saat pertama dibuka
  updater.rs             Pembaruan aplikasi dari GitHub Releases
  net.rs                 Unduhan HTTP lewat curl sistem
  error.rs               AppError → { kind, message } untuk UI
scripts/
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
Alat pengunduh tidak perlu disiapkan manual: aplikasi mengunduhnya sendiri saat pertama dibuka (butuh internet sekali, sekitar 130 MB) ke `~/Library/Application Support/id.tontonanku.app/bin/` (Windows: `%LOCALAPPDATA%\id.tontonanku.app\bin\`). Sumbernya:
- yt-dlp: [github.com/yt-dlp/yt-dlp/releases](https://github.com/yt-dlp/yt-dlp/releases)
- ffmpeg & ffprobe: [github.com/eugeneware/ffmpeg-static/releases](https://github.com/eugeneware/ffmpeg-static/releases) (static build)
- Deno: [github.com/denoland/deno/releases](https://github.com/denoland/deno/releases)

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
npm run tauri build -- --target x86_64-apple-darwin
```

## Build untuk Windows

```powershell
npm install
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

- **Format video**: sampai 1080p, yt-dlp diminta mengutamakan H.264 + AAC dalam MP4 (`-S vcodec:h264,res,acodec:aac`) karena itulah yang pasti bisa diputar WKWebView. YouTube hanya menyediakan 1440p dan 4K dalam VP9/AV1, jadi untuk "Terbaik", 1440p dan 4K aplikasi mengambil VP9 (didukung macOS 11+ dan WebView2), bukan AV1 yang hanya bisa diputar di Mac dengan chip M3 ke atas. Bila perangkat tidak bisa memutar berkas VP9, pemutar pindah ke resolusi lain yang sudah diunduh.
- **Progress**: yt-dlp dijalankan dengan `--newline --progress-template` khusus; Rust membaca stdout baris per baris dan mengirim event `download://job` (dibatasi ±5 kali/detik) ke UI.
- **Error**: stderr yt-dlp diklasifikasikan menjadi `invalid_url`, `disk_full`, `ytdlp` (video privat/tidak tersedia, tidak ada koneksi, format tidak ada, dsb.). Ruang disk juga dicek sebelum mulai (minimal 300 MB).
- **Alat pengunduh**: yt-dlp, ffmpeg, ffprobe, dan Deno diunduh ke folder `bin/` di data aplikasi saat pertama dibuka (`tools.rs`). Di macOS setiap berkas diberi tanda tangan ad-hoc (`codesign -s -`) karena Apple Silicon menolak program tanpa tanda tangan. Tombol di Pengaturan menjalankan `yt-dlp -U` pada salinan itu, atau mengunduh ulang semua alat.
- **Penandatanganan**: build ditandatangani ad-hoc tanpa hardened runtime.
- **Akses berkas**: video diputar lewat asset protocol Tauri; folder unduhan didaftarkan ke scope saat aplikasi mulai dan saat folder diganti.
- **Panic**: profil rilis memakai `panic = "unwind"`. Dengan `abort`, exception Objective-C dari WebKit saat permintaan video dibatalkan (pindah video, PiP, seek) membuat aplikasi langsung tertutup.
- **Banyak resolusi**: tabel `video_files` menyimpan semua berkas per video. Resolusi tambahan diberi akhiran nama (`judul [id] 720p.mp4`) dan tidak mengunduh ulang thumbnail/subtitle. Dua kualitas dari video yang sama diunduh bergiliran.
- **Pembaruan aplikasi**: memakai API GitHub Releases dan `curl` bawaan sistem (tanpa kunci tanda tangan updater Tauri). Di macOS, DMG dipasang menggantikan `.app` lalu aplikasi dibuka ulang; di Windows, penginstal NSIS dijalankan.
