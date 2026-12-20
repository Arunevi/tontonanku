//! Operasi pustaka lokal: izin akses berkas untuk WebView dan penghapusan berkas.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::db::Video;
use crate::error::{AppError, AppResult};

pub const EVENT_LIBRARY_CHANGED: &str = "library://changed";

/// Mengizinkan WebView membaca berkas lewat protokol `asset://`.
pub fn allow_path(app: &AppHandle, path: &Path) {
    let scope = app.asset_protocol_scope();
    if let Some(dir) = path.parent() {
        let _ = scope.allow_directory(dir, true);
    }
}

pub fn allow_dir(app: &AppHandle, dir: &Path) {
    let _ = app.asset_protocol_scope().allow_directory(dir, true);
}

/// Mengizinkan semua folder yang dipakai video di pustaka (mis. setelah folder
/// unduhan dipindah, video lama tetap bisa diputar).
pub fn allow_all(app: &AppHandle, videos: &[Video]) {
    let mut dirs: Vec<PathBuf> = videos
        .iter()
        .filter_map(|v| Path::new(&v.file_path).parent().map(Path::to_path_buf))
        .collect();
    dirs.sort();
    dirs.dedup();
    for d in dirs {
        allow_dir(app, &d);
    }
}

/// Menghapus berkas video beserta thumbnail, subtitle, dan info.json-nya.
pub fn delete_files(video: &Video) -> AppResult<()> {
    let file = Path::new(&video.file_path);
    let stem = file.with_extension("").to_string_lossy().into_owned();
    let mut targets: Vec<PathBuf> = vec![file.to_path_buf(), PathBuf::from(format!("{stem}.info.json"))];
    targets.extend(video.files.iter().map(|f| PathBuf::from(&f.file_path)));
    if let Some(t) = &video.thumbnail_path {
        targets.push(PathBuf::from(t));
    }
    targets.extend(video.subtitles.iter().map(|s| PathBuf::from(&s.path)));
    for t in targets {
        match std::fs::remove_file(&t) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    // Hapus folder kanal kalau sudah kosong.
    if let Some(dir) = file.parent() {
        let _ = std::fs::remove_dir(dir);
    }
    Ok(())
}

// ---------- Inspeksi berkas ----------

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamInfo {
    pub codec: Option<String>,
    pub profile: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub fps: Option<f64>,
    pub bitrate: Option<i64>,
    pub pix_fmt: Option<String>,
    pub sample_rate: Option<i64>,
    pub channels: Option<i64>,
    pub channel_layout: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileInspection {
    /// "1080p", "audio", … (kosong untuk berkas pendamping)
    pub label: String,
    /// "media" | "thumbnail" | "subtitle" | "info"
    pub kind: String,
    pub path: String,
    pub exists: bool,
    pub size: i64,
    /// Waktu ubah terakhir (ms sejak epoch).
    pub modified: Option<i64>,
    pub container: Option<String>,
    pub duration: Option<f64>,
    pub bitrate: Option<i64>,
    pub video: Option<StreamInfo>,
    pub audio: Option<StreamInfo>,
    /// Benar untuk berkas utama yang dipakai galeri.
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    pub video_id: String,
    pub files: Vec<FileInspection>,
    pub extras: Vec<FileInspection>,
    pub total_size: i64,
    pub folder: Option<String>,
    /// `false` bila ffprobe tidak ada, sehingga detail codec tidak bisa dibaca.
    pub probed: bool,
}

fn base_info(path: &Path, kind: &str, label: &str) -> FileInspection {
    let meta = std::fs::metadata(path).ok();
    FileInspection {
        label: label.into(),
        kind: kind.into(),
        path: path.to_string_lossy().into_owned(),
        exists: meta.is_some(),
        size: meta.as_ref().map(|m| m.len() as i64).unwrap_or(0),
        modified: meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64),
        ..Default::default()
    }
}

fn ffprobe_command(app: &AppHandle) -> Option<tauri_plugin_shell::process::Command> {
    use tauri_plugin_shell::ShellExt;
    let dir = crate::downloader::ytdlp::sidecar_dir()?;
    let exe = dir.join(if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" });
    if exe.exists() {
        Some(app.shell().command(exe))
    } else {
        app.shell().sidecar("ffprobe").ok()
    }
}

fn num_str(v: &serde_json::Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

fn rate(v: Option<&serde_json::Value>) -> Option<f64> {
    let s = v?.as_str()?;
    let (a, b) = s.split_once('/').unwrap_or((s, "1"));
    let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
    (b > 0.0 && a > 0.0).then(|| (a / b * 100.0).round() / 100.0)
}

/// Mengisi info container/stream dari keluaran JSON `ffprobe`.
pub fn apply_probe(fi: &mut FileInspection, probe: &serde_json::Value) {
    let fmt = &probe["format"];
    fi.container = fmt["format_long_name"].as_str().or(fmt["format_name"].as_str()).map(String::from);
    fi.duration = num_str(&fmt["duration"]);
    fi.bitrate = num_str(&fmt["bit_rate"]).map(|b| b as i64);
    let empty = vec![];
    for st in probe["streams"].as_array().unwrap_or(&empty) {
        let kind = st["codec_type"].as_str().unwrap_or("");
        let info = StreamInfo {
            codec: st["codec_long_name"].as_str().or(st["codec_name"].as_str()).map(String::from),
            profile: st["profile"].as_str().map(String::from),
            width: st["width"].as_i64(),
            height: st["height"].as_i64(),
            fps: rate(st.get("avg_frame_rate")).or_else(|| rate(st.get("r_frame_rate"))),
            bitrate: num_str(&st["bit_rate"]).map(|b| b as i64),
            pix_fmt: st["pix_fmt"].as_str().map(String::from),
            sample_rate: num_str(&st["sample_rate"]).map(|r| r as i64),
            channels: st["channels"].as_i64(),
            channel_layout: st["channel_layout"].as_str().map(String::from),
            language: st["tags"]["language"].as_str().map(String::from),
        };
        match kind {
            "video" if fi.video.is_none() && st["disposition"]["attached_pic"].as_i64() != Some(1) => fi.video = Some(info),
            "audio" if fi.audio.is_none() => fi.audio = Some(info),
            _ => {}
        }
    }
}

pub async fn inspect(app: &AppHandle, video: &Video) -> Inspection {
    let mut files: Vec<FileInspection> = Vec::new();
    let mut media: Vec<(String, String)> = video.files.iter().map(|f| (f.label.clone(), f.file_path.clone())).collect();
    if !media.iter().any(|(_, p)| p == &video.file_path) {
        media.insert(0, (crate::db::VideoFile::label_for(video.height, video.audio_only), video.file_path.clone()));
    }
    let mut probed = false;
    for (label, path) in media {
        let mut fi = base_info(Path::new(&path), "media", &label);
        fi.primary = path == video.file_path;
        if fi.exists {
            if let Some(cmd) = ffprobe_command(app) {
                let out = cmd
                    .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams", &path])
                    .output()
                    .await;
                if let Ok(out) = out {
                    if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                        apply_probe(&mut fi, &json);
                        probed = true;
                    }
                }
            }
        }
        files.push(fi);
    }
    let mut extras = Vec::new();
    if let Some(t) = &video.thumbnail_path {
        extras.push(base_info(Path::new(t), "thumbnail", "Thumbnail"));
    }
    for s in &video.subtitles {
        extras.push(base_info(Path::new(&s.path), "subtitle", &s.lang));
    }
    let info = crate::downloader::ytdlp::info_path(Path::new(&video.file_path));
    if info.exists() {
        extras.push(base_info(&info, "info", "Info yt-dlp"));
    }
    let total_size = files.iter().chain(extras.iter()).map(|f| f.size).sum();
    Inspection {
        video_id: video.id.clone(),
        files,
        extras,
        total_size,
        folder: Path::new(&video.file_path).parent().map(|p| p.to_string_lossy().into_owned()),
        probed,
    }
}

/// Membuka Finder (macOS) / Explorer (Windows) dengan berkas terpilih.
pub fn reveal(path: &Path) -> AppResult<()> {
    if !path.exists() {
        return Err(AppError::NotFound("berkas di disk".into()));
    }
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg("-R").arg(path);
        c
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("explorer");
        c.arg(format!("/select,{}", path.display()));
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path.parent().unwrap_or(path));
        c
    };
    cmd.spawn().map(|_| ()).map_err(AppError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ffprobe_json() {
        let probe = serde_json::json!({
            "format": { "format_name": "mov,mp4", "format_long_name": "QuickTime / MOV", "duration": "212.5", "bit_rate": "2500000" },
            "streams": [
                { "codec_type": "video", "codec_name": "h264", "profile": "High", "width": 1920, "height": 1080, "avg_frame_rate": "30000/1001", "bit_rate": "2300000", "pix_fmt": "yuv420p" },
                { "codec_type": "audio", "codec_name": "aac", "sample_rate": "44100", "channels": 2, "channel_layout": "stereo", "tags": { "language": "eng" } }
            ]
        });
        let mut fi = FileInspection::default();
        apply_probe(&mut fi, &probe);
        assert_eq!(fi.container.as_deref(), Some("QuickTime / MOV"));
        assert_eq!(fi.duration, Some(212.5));
        let v = fi.video.unwrap();
        assert_eq!(v.height, Some(1080));
        assert_eq!(v.fps, Some(29.97));
        let a = fi.audio.unwrap();
        assert_eq!(a.sample_rate, Some(44100));
        assert_eq!(a.language.as_deref(), Some("eng"));
    }
}
