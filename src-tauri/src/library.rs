//! Operasi pustaka lokal: izin akses berkas untuk WebView dan penghapusan berkas.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use crate::db::Video;
use crate::error::AppResult;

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
