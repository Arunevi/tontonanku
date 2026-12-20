//! Alat pengunduh (yt-dlp, ffmpeg, ffprobe, Deno) tidak dibawa di dalam
//! penginstal supaya ukurannya kecil. Saat aplikasi pertama kali dibuka,
//! alat diunduh dari rilis resminya di GitHub ke folder data aplikasi.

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

/// Lokasi alat yang siap dipakai, atau `None` bila belum diunduh.
pub fn path(tool: Tool) -> Option<PathBuf> {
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
    ToolsStatus {
        ready: tools.iter().all(|t| t.ready),
        installing: INSTALLING.load(Ordering::SeqCst),
        tools,
        folder: bin_dir().map(|d| d.to_string_lossy().into_owned()),
    }
}

/// Error yang dipakai saat alat dibutuhkan tetapi belum ada.
pub fn missing_error(tool: Tool) -> AppError {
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
