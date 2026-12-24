//! Alat pengunduh (yt-dlp, ffmpeg, ffprobe, Deno) tidak dibawa di dalam
//! penginstal supaya ukurannya kecil. Saat aplikasi pertama kali dibuka,
//! alat diunduh dari rilis resminya di GitHub ke folder data aplikasi.
//!
//! Android berbeda: program hanya boleh dijalankan dari folder pustaka native
//! milik APK, jadi alatnya dibawa di dalam APK (pustaka youtubedl-android:
//! Python + yt-dlp, ffmpeg, ffprobe, QuickJS). `MainActivity` membuka arsipnya
//! saat pertama dibuka lalu memberi tahu lokasinya lewat variabel lingkungan.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::error::{AppError, AppResult};
use crate::net;

pub const EVENT_PROGRESS: &str = "tools://progress";
const FFMPEG_RELEASE: &str = "b6.1.1";

static BIN_DIR: OnceLock<PathBuf> = OnceLock::new();
static INSTALLING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    YtDlp,
    Ffmpeg,
    Ffprobe,
    Deno,
}

pub const ALL: [Tool; 4] = [Tool::YtDlp, Tool::Ffmpeg, Tool::Ffprobe, Tool::Deno];

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Tool::YtDlp => "yt-dlp",
            Tool::Ffmpeg => "ffmpeg",
            Tool::Ffprobe => "ffprobe",
            Tool::Deno => "deno",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tool::YtDlp => "yt-dlp (pengunduh video)",
            Tool::Ffmpeg => "ffmpeg (penggabung video dan audio)",
            Tool::Ffprobe => "ffprobe (pembaca detail berkas)",
            Tool::Deno if cfg!(target_os = "android") => "QuickJS (dibutuhkan YouTube)",
            Tool::Deno => "Deno (dibutuhkan YouTube)",
        }
    }

    pub fn file_name(self) -> String {
        if cfg!(windows) {
            format!("{}.exe", self.name())
        } else {
            self.name().to_string()
        }
    }
}

/// Cara mengemas berkas di server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Packing {
    Plain,
    Gzip,
    /// Zip yang berisi berkas dengan nama tertentu.
    Zip,
}

/// Alamat unduhan untuk sistem dan arsitektur tertentu.
pub fn source(tool: Tool, os: &str, arch: &str) -> Option<(String, Packing)> {
    let ffmpeg_platform = match (os, arch) {
        ("macos", "aarch64") => "darwin-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("windows", "x86_64") => "win32-x64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        _ => return None,
    };
    let triple = match (os, arch) {
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        _ => return None,
    };
    Some(match tool {
        Tool::YtDlp => {
            let asset = match (os, arch) {
                ("macos", _) => "yt-dlp_macos",
                ("windows", _) => "yt-dlp.exe",
                ("linux", "aarch64") => "yt-dlp_linux_aarch64",
                _ => "yt-dlp_linux",
            };
            (format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{asset}"), Packing::Plain)
        }
        Tool::Ffmpeg | Tool::Ffprobe => (
            format!(
                "https://github.com/eugeneware/ffmpeg-static/releases/download/{FFMPEG_RELEASE}/{}-{ffmpeg_platform}.gz",
                tool.name()
            ),
            Packing::Gzip,
        ),
        Tool::Deno => (format!("https://github.com/denoland/deno/releases/latest/download/deno-{triple}.zip"), Packing::Zip),
    })
}

fn os_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else {
        "linux"
    }
}

/// Dipanggil sekali saat aplikasi mulai.
pub fn init(bin_dir: PathBuf) {
    let _ = BIN_DIR.set(bin_dir);
}

pub fn bin_dir() -> Option<&'static Path> {
    BIN_DIR.get().map(PathBuf::as_path)
}

/// Folder sidecar lama (di samping executable): dipakai saat pengembangan
/// bila `npm run sidecars` pernah dijalankan.
fn legacy_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// Alat di Android: dibawa APK, dibuka `MainActivity` saat pertama dibuka.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub mod android {
    use std::path::PathBuf;

    /// Lokasi yang diberikan `MainActivity` lewat variabel lingkungan.
    pub struct Dirs {
        /// Folder pustaka native APK (satu-satunya tempat program boleh dijalankan).
        pub native: PathBuf,
        /// Folder tempat arsip Python dan ffmpeg dibuka (noBackupFilesDir/youtubedl-android).
        pub tools: PathBuf,
        pub cache: PathBuf,
    }

    pub fn dirs() -> Option<Dirs> {
        let get = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        Some(Dirs { native: get("TONTONANKU_NATIVE_DIR")?, tools: get("TONTONANKU_TOOLS_DIR")?, cache: get("TONTONANKU_CACHE_DIR")? })
    }

    /// Arsip sudah dibuka dan alat siap dipakai.
    pub fn ready() -> bool {
        dirs().map(|d| d.tools.join("ttk-ready").is_file()).unwrap_or(false)
    }

    /// Membuka arsip Python dan ffmpeg dari APK ke folder alat (sekali per versi APK),
    /// lalu menulis penanda `ttk-ready`. Dijalankan di latar saat aplikasi dimulai.
    ///
    /// Dulu memakai `YoutubeDL.init()` dari pustaka youtubedl-android, tetapi di HP
    /// sungguhan itu gagal (ExceptionInInitializerError saat kelas pustaka dimuat).
    /// Kode Rust ini tidak bergantung pada kelas Java pustaka itu.
    pub fn prepare() {
        let Some(d) = dirs() else { return };
        let _ = std::fs::create_dir_all(&d.tools);
        let ready = d.tools.join("ttk-ready");
        let error = d.tools.join("ttk-error");
        let app_stamp = std::env::var("TONTONANKU_APP_STAMP").unwrap_or_default();
        let size = |name: &str| std::fs::metadata(d.native.join(name)).map(|m| m.len()).unwrap_or(0);
        let stamp = format!("{app_stamp}|{}|{}", size("libpython.zip.so"), size("libffmpeg.zip.so"));
        let pkg = d.tools.join("packages");
        if std::fs::read_to_string(&ready).ok().as_deref() == Some(stamp.as_str())
            && pkg.join("python").join("usr").is_dir()
            && d.tools.join("yt-dlp").join("yt-dlp").is_file()
        {
            return;
        }
        let _ = std::fs::remove_file(&ready);
        // APK baru membawa yt-dlp sendiri: yang diunduh dulu dibuang bila lebih lama.
        let tidy = || {
            let bundled = ytdlp_file_version(&d.tools.join("yt-dlp").join("yt-dlp"));
            let active = d.tools.join("yt-dlp").join(active_ytdlp(&d.tools.join("yt-dlp")));
            if bundled.is_some() && ytdlp_file_version(&active) <= bundled {
                let _ = std::fs::remove_file(d.tools.join("yt-dlp").join(CURRENT));
            }
        };
        let result = (|| -> Result<(), String> {
            for (zip, dir) in [("libpython.zip.so", "python"), ("libffmpeg.zip.so", "ffmpeg")] {
                let target = pkg.join(dir);
                let _ = std::fs::remove_dir_all(&target);
                std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
                unzip(&d.native.join(zip), &target).map_err(|e| format!("{zip}: {e}"))?;
            }
            // yt-dlp disalin MainActivity dari sumber daya APK; tunggu sampai selesai.
            let marker = d.tools.join("ttk-ytdlp");
            for _ in 0..240 {
                if std::fs::read_to_string(&marker).ok().as_deref() == Some(app_stamp.as_str()) {
                    tidy();
                    return Ok(());
                }
                if error.is_file() {
                    return Err(std::fs::read_to_string(&error).unwrap_or_default());
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            Err("yt-dlp belum tersalin dari APK".into())
        })();
        match result {
            Ok(()) => {
                let _ = std::fs::write(&ready, &stamp);
                let _ = std::fs::remove_file(&error);
            }
            Err(e) => {
                log::warn!("alat pengunduh gagal disiapkan: {e}");
                let _ = std::fs::write(&error, e);
            }
        }
    }

    /// Membuka arsip zip ke `target`, termasuk symlink (arsip Python memakainya untuk pustaka).
    pub fn unzip(src: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
        use std::io::Read;
        let other = |e: zip::result::ZipError| std::io::Error::other(e.to_string());
        let mut archive = zip::ZipArchive::new(std::fs::File::open(src)?).map_err(other)?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(other)?;
            // Nama yang keluar dari folder tujuan (zip slip) dilewati.
            let Some(rel) = entry.enclosed_name() else { continue };
            let dest = target.join(rel);
            let mode = entry.unix_mode().unwrap_or(0);
            if entry.is_dir() {
                std::fs::create_dir_all(&dest)?;
            } else if mode & 0o170000 == 0o120000 {
                let mut link = String::new();
                entry.read_to_string(&mut link)?;
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let _ = std::fs::remove_file(&dest);
                #[cfg(unix)]
                std::os::unix::fs::symlink(link.trim_end_matches('\0'), &dest)?;
                #[cfg(not(unix))]
                let _ = link;
            } else {
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut out = std::fs::File::create(&dest)?;
                std::io::copy(&mut entry, &mut out)?;
                #[cfg(unix)]
                if mode & 0o777 != 0 {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(mode & 0o777));
                }
            }
        }
        Ok(())
    }

    /// Berkas penunjuk yt-dlp yang sedang dipakai (hasil pembaruan di HP).
    const CURRENT: &str = "current";

    /// Nama berkas yt-dlp yang dipakai: hasil pembaruan bila ada, kalau tidak bawaan APK.
    ///
    /// Tiap versi disimpan dengan nama sendiri (bukan menimpa yang lama), karena Python
    /// membaca arsip yt-dlp sedikit demi sedikit selama unduhan berjalan.
    pub fn active_ytdlp(dir: &std::path::Path) -> String {
        std::fs::read_to_string(dir.join(CURRENT))
            .ok()
            .map(|n| n.trim().to_string())
            .filter(|n| n.starts_with("yt-dlp-") && !n.contains('/') && dir.join(n).is_file())
            .unwrap_or_else(|| "yt-dlp".into())
    }

    /// Versi yt-dlp di dalam arsip (`yt_dlp/version.py`), mis. `[2026, 12, 12]`.
    pub fn ytdlp_file_version(file: &std::path::Path) -> Option<Vec<u64>> {
        use std::io::Read;
        let mut zip = zip::ZipArchive::new(std::fs::File::open(file).ok()?).ok()?;
        let mut text = String::new();
        zip.by_name("yt_dlp/version.py").ok()?.read_to_string(&mut text).ok()?;
        let line = text.lines().find(|l| l.starts_with("__version__"))?;
        let v = line.split(['\'', '"']).nth(1)?;
        Some(super::version_parts(v))
    }

    /// Mengunduh yt-dlp dari rilis resmi, memeriksa SHA-256-nya, mencobanya, lalu
    /// memakainya. `None` berarti yang dipakai sudah yang terbaru.
    pub fn update_ytdlp(repo: &str) -> Result<Option<String>, String> {
        let d = dirs().ok_or("Alat pengunduh belum siap.")?;
        let python = python().filter(|_| ready()).ok_or("Alat pengunduh masih disiapkan.")?;
        update_ytdlp_in(&d.tools.join("yt-dlp"), &python, env(), &format!("https://github.com/{repo}/releases/latest/download/"))
    }

    pub fn update_ytdlp_in(
        dir: &std::path::Path,
        python: &std::path::Path,
        env: Vec<(String, String)>,
        base: &str,
    ) -> Result<Option<String>, String> {
        const SCRIPT: &str = r#"
import hashlib, sys, urllib.request
base, current, dest = sys.argv[1:4]
def get(name):
    req = urllib.request.Request(base + name, headers={"User-Agent": "TontonanKu-updater"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return r.read()
try:
    sums = get("SHA2-256SUMS").decode()
    want = next((l.split()[0] for l in sums.splitlines() if l.split()[1:] == ["yt-dlp"]), None)
    if not want:
        sys.exit("checksum yt-dlp tidak ditemukan")
    with open(current, "rb") as f:
        if hashlib.sha256(f.read()).hexdigest() == want:
            print("same"); sys.exit(0)
    data = get("yt-dlp")
    if hashlib.sha256(data).hexdigest() != want:
        sys.exit("berkas yt-dlp rusak saat diunduh")
    with open(dest, "wb") as f:
        f.write(data)
    print("new")
except OSError as e:
    sys.exit("tidak bisa mengunduh: " + str(e))
"#;
        let active = dir.join(active_ytdlp(dir));
        let tmp = dir.join("download.tmp");
        let _ = std::fs::remove_file(&tmp);
        let run = |args: &[&std::ffi::OsStr]| {
            std::process::Command::new(python).envs(env.clone()).args(args).output().map_err(|e| e.to_string())
        };
        let out = run(&["-c".as_ref(), SCRIPT.as_ref(), base.as_ref(), active.as_os_str(), tmp.as_os_str()])?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        if String::from_utf8_lossy(&out.stdout).trim() != "new" {
            return Ok(None);
        }
        let (new, old) = (ytdlp_file_version(&tmp), ytdlp_file_version(&active));
        if new.is_none() || new <= old {
            // Kanal stabil bisa lebih lama daripada versi harian yang sudah dipakai.
            let _ = std::fs::remove_file(&tmp);
            return Ok(None);
        }
        // Dicoba dulu: versi baru mungkin butuh Python yang lebih baru daripada bawaan APK.
        let test = run(&[tmp.as_os_str(), "--version".as_ref()])?;
        if !test.status.success() {
            let _ = std::fs::remove_file(&tmp);
            return Err("yt-dlp versi baru tidak cocok dengan aplikasi ini. Perbarui TontonanKu dulu.".into());
        }
        let version = String::from_utf8_lossy(&test.stdout).trim().to_string();
        let name = format!("yt-dlp-{}", version.replace(|c: char| !c.is_ascii_alphanumeric() && c != '.', "_"));
        std::fs::rename(&tmp, dir.join(&name)).map_err(|e| e.to_string())?;
        let pointer = dir.join("current.tmp");
        std::fs::write(&pointer, &name).and_then(|_| std::fs::rename(&pointer, dir.join(CURRENT))).map_err(|e| e.to_string())?;
        Ok(Some(version))
    }

    /// Membuang yt-dlp hasil pembaruan lama yang tidak dipakai lagi (saat aplikasi dimulai).
    pub fn clean_old_ytdlp() {
        let Some(dir) = dirs().map(|d| d.tools.join("yt-dlp")) else { return };
        let active = active_ytdlp(&dir);
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name != active && (name.starts_with("yt-dlp-") || name == "download.tmp") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    /// Pesan bila penyiapan alat gagal.
    pub fn error() -> Option<String> {
        let d = dirs()?;
        std::fs::read_to_string(d.tools.join("ttk-error")).ok().filter(|s| !s.trim().is_empty())
    }

    pub fn python() -> Option<PathBuf> {
        dirs().map(|d| d.native.join("libpython.so"))
    }

    /// Lokasi tiap alat (sama dengan yang dipakai youtubedl-android).
    pub fn tool_path(tool: super::Tool) -> Option<PathBuf> {
        let d = dirs()?;
        Some(match tool {
            super::Tool::YtDlp => {
                let dir = d.tools.join("yt-dlp");
                let name = active_ytdlp(&dir);
                dir.join(name)
            }
            super::Tool::Ffmpeg => d.native.join("libffmpeg.so"),
            super::Tool::Ffprobe => d.native.join("libffprobe.so"),
            super::Tool::Deno => d.native.join("libqjs.so"),
        })
    }

    /// Variabel lingkungan untuk menjalankan Python dan ffmpeg dari APK.
    pub fn env() -> Vec<(String, String)> {
        let Some(d) = dirs() else { return vec![] };
        let pkg = d.tools.join("packages");
        let s = |p: PathBuf| p.to_string_lossy().into_owned();
        let python = pkg.join("python").join("usr");
        let path = std::env::var("PATH").unwrap_or_else(|_| "/system/bin".into());
        vec![
            (
                "LD_LIBRARY_PATH".into(),
                format!("{}:{}:{}", s(python.join("lib")), s(pkg.join("ffmpeg").join("usr").join("lib")), s(pkg.join("aria2c").join("usr").join("lib"))),
            ),
            ("SSL_CERT_FILE".into(), s(python.join("etc").join("tls").join("cert.pem"))),
            ("PATH".into(), format!("{path}:{}", s(d.native.clone()))),
            ("PYTHONHOME".into(), s(python.clone())),
            ("HOME".into(), s(python)),
            ("TMPDIR".into(), s(d.cache)),
            ("PYTHONUNBUFFERED".into(), "1".into()),
        ]
    }
}

/// Membuat perintah untuk menjalankan alat. Gagal bila alat belum siap.
pub fn command(app: &AppHandle, tool: Tool) -> AppResult<tauri_plugin_shell::process::Command> {
    use tauri_plugin_shell::ShellExt;
    let exe = path(tool).ok_or_else(|| missing_error(tool))?;
    #[cfg(target_os = "android")]
    {
        // yt-dlp di Android berupa arsip Python, dijalankan lewat Python dari APK.
        let cmd = if tool == Tool::YtDlp {
            let python = android::python().ok_or_else(|| missing_error(tool))?;
            app.shell().command(python).arg(exe)
        } else {
            app.shell().command(exe)
        };
        Ok(cmd.envs(android::env()))
    }
    #[cfg(not(target_os = "android"))]
    Ok(app.shell().command(exe))
}

/// Argumen yt-dlp untuk lokasi ffmpeg dan runtime JavaScript.
pub fn ytdlp_tool_args() -> Vec<String> {
    let mut args = Vec::new();
    if let Some(ffmpeg) = path(Tool::Ffmpeg) {
        // Desktop: folder (yt-dlp mencari ffmpeg dan ffprobe di sana).
        // Android: berkasnya langsung, karena namanya libffmpeg.so.
        let loc = if cfg!(target_os = "android") { Some(ffmpeg.clone()) } else { ffmpeg.parent().map(Path::to_path_buf) };
        if let Some(loc) = loc {
            args.push("--ffmpeg-location".into());
            args.push(loc.to_string_lossy().into_owned());
        }
    }
    if let Some(js) = path(Tool::Deno) {
        // YouTube kini butuh runtime JavaScript untuk memecahkan tantangan JS.
        let runtime = if cfg!(target_os = "android") { "quickjs" } else { "deno" };
        args.push("--js-runtimes".into());
        args.push(format!("{runtime}:{}", js.to_string_lossy()));
    }
    args
}

/// "2026.12.12" → `[2026, 12, 12]`; versi harian punya angka keempat.
pub fn version_parts(v: &str) -> Vec<u64> {
    v.trim().split('.').map_while(|p| p.parse().ok()).collect()
}

/// Kanal yt-dlp. Versi harian (nightly) memuat perbaikan YouTube paling baru.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Nightly,
}

/// Bertambah setiap yt-dlp berhasil diperbarui.
static YTDLP_GENERATION: AtomicU64 = AtomicU64::new(0);
static YTDLP_UPDATING: tokio::sync::Mutex<Option<Instant>> = tokio::sync::Mutex::const_new(None);

pub fn ytdlp_generation() -> u64 {
    YTDLP_GENERATION.load(Ordering::SeqCst)
}

pub async fn ytdlp_version(app: &AppHandle) -> Option<String> {
    let out = command(app, Tool::YtDlp).ok()?.arg("--version").output().await.ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

async fn update_ytdlp_now(app: &AppHandle, channel: Channel) -> AppResult<Option<String>> {
    if cfg!(target_os = "android") {
        let repo = match channel {
            Channel::Stable => "yt-dlp/yt-dlp",
            Channel::Nightly => "yt-dlp/yt-dlp-nightly-builds",
        };
        return tauri::async_runtime::spawn_blocking(move || android::update_ytdlp(repo))
            .await
            .map_err(|e| AppError::Other(e.to_string()))?
            .map_err(|e| AppError::YtDlp(format!("Gagal memperbarui yt-dlp: {e}")));
    }
    let before = ytdlp_version(app).await;
    let cmd = command(app, Tool::YtDlp)?;
    let out = match channel {
        Channel::Stable => cmd.arg("-U"),
        Channel::Nightly => cmd.args(["--update-to", "nightly"]),
    }
    .output()
    .await?;
    if !out.status.success() {
        let lines: Vec<String> = [&out.stderr, &out.stdout]
            .iter()
            .flat_map(|b| String::from_utf8_lossy(b).lines().map(String::from).collect::<Vec<_>>())
            .collect();
        return Err(match crate::downloader::ytdlp::classify_error(&lines) {
            AppError::YtDlp(m) => AppError::YtDlp(format!("Gagal memperbarui yt-dlp. {m}")),
            other => other,
        });
    }
    let after = ytdlp_version(app).await;
    Ok(after.filter(|a| Some(a) != before.as_ref()))
}

/// Memperbarui yt-dlp. Mengembalikan versi baru, atau `None` bila sudah terbaru.
pub async fn update_ytdlp(app: &AppHandle, channel: Channel) -> AppResult<Option<String>> {
    let _guard = YTDLP_UPDATING.lock().await;
    let result = update_ytdlp_now(app, channel).await?;
    if result.is_some() {
        YTDLP_GENERATION.fetch_add(1, Ordering::SeqCst);
    }
    Ok(result)
}

/// Dipanggil saat YouTube menolak unduhan (mis. HTTP 403): yt-dlp diperbarui ke versi
/// harian. `true` bila yt-dlp sekarang lebih baru daripada saat unduhan dimulai
/// (`since`), jadi unduhan layak diulang. Beberapa unduhan yang gagal bersamaan
/// berbagi satu pembaruan.
pub async fn refresh_ytdlp(app: &AppHandle, since: u64) -> bool {
    let mut last = YTDLP_UPDATING.lock().await;
    if ytdlp_generation() != since {
        return true;
    }
    if last.map(|t| t.elapsed() < Duration::from_secs(10 * 60)).unwrap_or(false) {
        return false;
    }
    match update_ytdlp_now(app, Channel::Nightly).await {
        Ok(v) => {
            *last = Some(Instant::now());
            if v.is_some() {
                YTDLP_GENERATION.fetch_add(1, Ordering::SeqCst);
            }
            v.is_some()
        }
        Err(e) => {
            log::warn!("yt-dlp tidak bisa diperbarui: {e}");
            false
        }
    }
}

const YTDLP_CHECKED: &str = "ytdlp_checked_at";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Memeriksa yt-dlp baru sekali sehari. YouTube sering berubah, dan yt-dlp lama
/// berhenti bisa mengunduh (HTTP 403) tanpa pembaruan.
pub fn start_ytdlp_worker(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(15)).await;
        loop {
            let db = &app.state::<crate::state::AppState>().db;
            let checked: i64 = db.get_setting(YTDLP_CHECKED).ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(0);
            if path(Tool::YtDlp).is_some() && crate::wifi::downloads_allowed() && crate::db::now_ms() - checked > DAY_MS {
                match update_ytdlp(&app, Channel::Stable).await {
                    Ok(_) => {
                        let _ = db.set_setting(YTDLP_CHECKED, &crate::db::now_ms().to_string());
                    }
                    Err(e) => log::info!("pemeriksaan yt-dlp dilewati: {e}"),
                }
            }
            tokio::time::sleep(Duration::from_secs(60 * 60)).await;
        }
    });
}

/// Lokasi alat yang siap dipakai, atau `None` bila belum diunduh.
pub fn path(tool: Tool) -> Option<PathBuf> {
    if cfg!(target_os = "android") {
        return android::tool_path(tool).filter(|p| android::ready() && p.is_file());
    }
    let installed = bin_dir().map(|d| d.join(tool.file_name()));
    if let Some(p) = installed.filter(|p| p.is_file()) {
        return Some(p);
    }
    legacy_dir().map(|d| d.join(tool.file_name())).filter(|p| p.is_file())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolState {
    pub name: String,
    pub label: String,
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsStatus {
    pub ready: bool,
    pub installing: bool,
    pub tools: Vec<ToolState>,
    pub folder: Option<String>,
}

pub fn status() -> ToolsStatus {
    let tools: Vec<ToolState> = ALL
        .iter()
        .map(|t| ToolState { name: t.name().into(), label: t.label().into(), ready: path(*t).is_some() })
        .collect();
    if cfg!(target_os = "android") {
        let ready = tools.iter().all(|t| t.ready);
        return ToolsStatus {
            ready,
            // Arsip sedang dibuka di latar sejak aplikasi dimulai.
            installing: !ready && android::error().is_none(),
            tools,
            folder: android::dirs().map(|d| d.tools.to_string_lossy().into_owned()),
        };
    }
    ToolsStatus {
        ready: tools.iter().all(|t| t.ready),
        installing: INSTALLING.load(Ordering::SeqCst),
        tools,
        folder: bin_dir().map(|d| d.to_string_lossy().into_owned()),
    }
}

/// Error yang dipakai saat alat dibutuhkan tetapi belum ada.
pub fn missing_error(tool: Tool) -> AppError {
    if cfg!(target_os = "android") {
        return AppError::Other(match android::error() {
            Some(e) => format!("Alat pengunduh gagal disiapkan: {}", e.trim()),
            None => "Alat pengunduh masih disiapkan (hanya saat pertama dibuka). Tunggu sebentar lalu coba lagi.".into(),
        });
    }
    AppError::Other(format!(
        "{} belum terpasang. Buka Pengaturan → Mesin pengunduh untuk mengunduh alat (butuh internet sekali saja).",
        tool.name()
    ))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    tool: String,
    label: String,
    index: usize,
    count: usize,
    downloaded: u64,
    total: Option<u64>,
    stage: String,
    done: bool,
    error: Option<String>,
}

fn decompress_gzip(src: &Path, dest: &Path) -> AppResult<()> {
    let mut input = flate2::read::GzDecoder::new(std::fs::File::open(src)?);
    let mut out = std::fs::File::create(dest)?;
    std::io::copy(&mut input, &mut out)?;
    Ok(())
}

fn extract_zip_member(src: &Path, member: &str, dest: &Path) -> AppResult<()> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(src)?)
        .map_err(|e| AppError::Other(format!("Arsip rusak: {e}")))?;
    let mut entry = archive
        .by_name(member)
        .map_err(|_| AppError::Other(format!("{member} tidak ada di dalam arsip.")))?;
    let mut out = std::fs::File::create(dest)?;
    std::io::copy(&mut entry, &mut out)?;
    Ok(())
}

/// Menyiapkan berkas hasil unduhan agar bisa dijalankan.
fn make_runnable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
    }
    // Di Mac Apple Silicon, program harus bertanda tangan (cukup ad-hoc) agar boleh dijalankan.
    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("codesign").args(["--force", "--sign", "-"]).arg(path).output();
        let _ = std::process::Command::new("xattr").args(["-d", "com.apple.quarantine"]).arg(path).output();
    }
}

async fn install_one(app: &AppHandle, tool: Tool, index: usize, count: usize) -> AppResult<()> {
    let dir = bin_dir().ok_or_else(|| AppError::Other("Folder alat belum siap.".into()))?;
    std::fs::create_dir_all(dir)?;
    let (url, packing) = source(tool, os_name(), std::env::consts::ARCH)
        .ok_or_else(|| AppError::Other("Sistem ini belum didukung untuk unduhan alat otomatis.".into()))?;
    let emit = |downloaded: u64, total: Option<u64>, stage: &str, done: bool, error: Option<String>| {
        let _ = app.emit(
            EVENT_PROGRESS,
            Progress {
                tool: tool.name().into(),
                label: tool.label().into(),
                index,
                count,
                downloaded,
                total,
                stage: stage.into(),
                done,
                error,
            },
        );
    };
    emit(0, None, "Menyiapkan", false, None);
    let total = {
        let u = url.clone();
        tauri::async_runtime::spawn_blocking(move || net::content_length(&u)).await.ok().flatten()
    };
    let tmp = dir.join(format!("{}.download", tool.name()));
    net::download(&url, &tmp, |n| emit(n, total, "Mengunduh", false, None)).await?;
    if let Some(t) = total {
        let got = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
        if got != t {
            let _ = std::fs::remove_file(&tmp);
            return Err(AppError::Other("Unduhan tidak lengkap. Coba lagi.".into()));
        }
    }
    emit(total.unwrap_or(0), total, "Membuka", false, None);
    let staged = dir.join(format!("{}.new", tool.file_name()));
    let result = match packing {
        Packing::Plain => std::fs::rename(&tmp, &staged).map_err(AppError::from),
        Packing::Gzip => decompress_gzip(&tmp, &staged),
        Packing::Zip => extract_zip_member(&tmp, &tool.file_name(), &staged),
    };
    let _ = std::fs::remove_file(&tmp);
    result?;
    make_runnable(&staged);
    let final_path = dir.join(tool.file_name());
    let _ = std::fs::remove_file(&final_path);
    std::fs::rename(&staged, &final_path)?;
    emit(total.unwrap_or(0), total, "Selesai", true, None);
    Ok(())
}

/// Mengunduh alat yang belum ada (atau semuanya bila `force`), satu per satu.
pub async fn install(app: &AppHandle, force: bool) -> AppResult<()> {
    if cfg!(target_os = "android") {
        return wait_android(app).await;
    }
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let todo: Vec<Tool> = ALL
        .iter()
        .copied()
        .filter(|t| force || path(*t).is_none())
        .collect();
    let count = todo.len();
    let mut result = Ok(());
    for (i, tool) in todo.into_iter().enumerate() {
        if let Err(e) = install_one(app, tool, i + 1, count).await {
            let _ = app.emit(
                EVENT_PROGRESS,
                Progress {
                    tool: tool.name().into(),
                    label: tool.label().into(),
                    index: i + 1,
                    count,
                    downloaded: 0,
                    total: None,
                    stage: "Gagal".into(),
                    done: true,
                    error: Some(e.to_string()),
                },
            );
            result = Err(e);
            break;
        }
    }
    INSTALLING.store(false, Ordering::SeqCst);
    result
}

/// Android: alat dibawa APK, cukup tunggu sampai arsipnya selesai dibuka.
async fn wait_android(app: &AppHandle) -> AppResult<()> {
    let count = ALL.len();
    let emit = |tool: Tool, i: usize, stage: &str, done: bool, error: Option<String>| {
        let _ = app.emit(
            EVENT_PROGRESS,
            Progress {
                tool: tool.name().into(),
                label: tool.label().into(),
                index: i + 1,
                count,
                downloaded: 0,
                total: None,
                stage: stage.into(),
                done,
                error,
            },
        );
    };
    emit(Tool::YtDlp, 0, "Menyiapkan", false, None);
    for _ in 0..600 {
        if let Some(e) = android::error() {
            let msg = format!("Alat pengunduh gagal disiapkan: {}", e.trim());
            emit(Tool::YtDlp, 0, "Gagal", true, Some(msg.clone()));
            return Err(AppError::Other(msg));
        }
        if ALL.iter().all(|t| path(*t).is_some()) {
            for (i, t) in ALL.iter().enumerate() {
                emit(*t, i, "Selesai", true, None);
            }
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    Err(AppError::Other("Penyiapan alat pengunduh terlalu lama. Tutup lalu buka lagi TontonanKu.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_sources() {
        let (u, p) = source(Tool::Ffmpeg, "macos", "aarch64").unwrap();
        assert!(u.ends_with("/ffmpeg-darwin-arm64.gz"));
        assert_eq!(p, Packing::Gzip);
        let (u, p) = source(Tool::Deno, "windows", "x86_64").unwrap();
        assert!(u.ends_with("deno-x86_64-pc-windows-msvc.zip"));
        assert_eq!(p, Packing::Zip);
        let (u, _) = source(Tool::YtDlp, "macos", "x86_64").unwrap();
        assert!(u.ends_with("/yt-dlp_macos"));
        assert!(source(Tool::YtDlp, "android", "aarch64").is_none());
    }

    #[test]
    #[cfg(unix)]
    fn unzips_with_symlinks() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("ttk-unzip-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let zp = dir.join("lib.zip.so");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        w.add_directory("usr/lib/", opts).unwrap();
        w.start_file("usr/lib/libpython3.11.so.1.0", opts.unix_permissions(0o644)).unwrap();
        w.write_all(b"elf").unwrap();
        w.add_symlink("usr/lib/libpython3.so", "libpython3.11.so.1.0", opts).unwrap();
        w.start_file("../luar", opts).unwrap();
        w.write_all(b"x").unwrap();
        w.finish().unwrap();
        let out = dir.join("out");
        android::unzip(&zp, &out).unwrap();
        assert_eq!(std::fs::read(out.join("usr/lib/libpython3.so")).unwrap(), b"elf");
        assert!(std::fs::symlink_metadata(out.join("usr/lib/libpython3.so")).unwrap().file_type().is_symlink());
        assert!(!dir.join("luar").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn compares_ytdlp_versions() {
        assert_eq!(version_parts("2026.12.12\n"), vec![2026, 12, 12]);
        assert!(version_parts("2026.12.12.232903") > version_parts("2026.12.12"));
        assert!(version_parts("2026.12.6") < version_parts("2026.12.12"));
        assert!(version_parts("2025.11.12") < version_parts("2026.8.19"));
    }

    #[test]
    fn picks_active_ytdlp() {
        let dir = std::env::temp_dir().join(format!("ttk-ytdlp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(android::active_ytdlp(&dir), "yt-dlp");
        // Penunjuk ke berkas yang tidak ada, atau ke luar folder, diabaikan.
        std::fs::write(dir.join("current"), "yt-dlp-2026.12.12").unwrap();
        assert_eq!(android::active_ytdlp(&dir), "yt-dlp");
        std::fs::write(dir.join("yt-dlp-2026.12.12"), "x").unwrap();
        assert_eq!(android::active_ytdlp(&dir), "yt-dlp-2026.12.12");
        std::fs::write(dir.join("current"), "yt-dlp-/../../x").unwrap();
        assert_eq!(android::active_ytdlp(&dir), "yt-dlp");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Butuh internet dan Python: `TTK_YTDLP=<yt-dlp lama> cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn updates_ytdlp_for_real() {
        let old = std::env::var("TTK_YTDLP").expect("TTK_YTDLP");
        let dir = std::env::temp_dir().join(format!("ttk-ytdlp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(old, dir.join("yt-dlp")).unwrap();
        let before = android::ytdlp_file_version(&dir.join("yt-dlp")).unwrap();
        let run = |repo: &str| android::update_ytdlp_in(&dir, Path::new("python3"), vec![], &format!("https://github.com/{repo}/releases/latest/download/"));
        let v = run("yt-dlp/yt-dlp").unwrap().expect("harus diperbarui");
        println!("{before:?} -> {v}");
        assert!(version_parts(&v) > before);
        assert_eq!(android::active_ytdlp(&dir), format!("yt-dlp-{v}"));
        assert_eq!(run("yt-dlp/yt-dlp").unwrap(), None);
        println!("nightly: {:?}", run("yt-dlp/yt-dlp-nightly-builds").unwrap());
        // Kembali ke kanal stabil tidak menurunkan versi.
        assert_eq!(run("yt-dlp/yt-dlp").unwrap(), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn extracts_archives() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("ttk-tools-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        // gzip
        let gz = dir.join("a.gz");
        let mut enc = flate2::write::GzEncoder::new(std::fs::File::create(&gz).unwrap(), flate2::Compression::fast());
        enc.write_all(b"halo").unwrap();
        enc.finish().unwrap();
        decompress_gzip(&gz, &dir.join("a")).unwrap();
        assert_eq!(std::fs::read(dir.join("a")).unwrap(), b"halo");
        // zip
        let zp = dir.join("b.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
        w.start_file("deno", zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(b"bin").unwrap();
        w.finish().unwrap();
        extract_zip_member(&zp, "deno", &dir.join("deno")).unwrap();
        assert_eq!(std::fs::read(dir.join("deno")).unwrap(), b"bin");
        assert!(extract_zip_member(&zp, "lain", &dir.join("x")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
