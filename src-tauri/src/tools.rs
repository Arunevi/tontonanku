//! Alat pengunduh (yt-dlp, ffmpeg, ffprobe, Deno) tidak dibawa di dalam
//! penginstal supaya ukurannya kecil. Saat aplikasi pertama kali dibuka,
//! alat diunduh dari rilis resminya di GitHub ke folder data aplikasi.
//!
//! Android berbeda: program hanya boleh dijalankan dari folder pustaka native
//! milik APK, jadi alatnya dibawa di dalam APK (pustaka youtubedl-android:
//! Python + yt-dlp, ffmpeg, ffprobe, QuickJS). `MainActivity` membuka arsipnya
//! saat pertama dibuka lalu memberi tahu lokasinya lewat variabel lingkungan.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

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
            super::Tool::YtDlp => d.tools.join("yt-dlp").join("yt-dlp"),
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
