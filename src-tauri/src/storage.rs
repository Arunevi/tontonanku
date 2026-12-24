//! Tempat menyimpan video di Android.
//!
//! Folder bawaan aplikasi (`Android/data/id.tontonanku.app`) ikut terhapus saat aplikasi
//! dicopot. Dengan izin "akses semua berkas", video dipindah ke `Movies/TontonanKu`, yang
//! tetap ada setelah dicopot dan dikenali lagi lewat cadangan otomatis (`backup.rs`).

use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::db::{Db, Video, VideoQuery};
use crate::error::{AppError, AppResult};
use crate::library;
use crate::state::AppState;

pub const EVENT_MOVE: &str = "storage://move";
const FOLDER: &str = "TontonanKu";
static MOVING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub dir: String,
    /// Video tetap ada setelah aplikasi dicopot. Di komputer selalu `true`.
    pub safe: bool,
    /// Jumlah video yang masih berada di folder yang ikut terhapus.
    pub at_risk: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MoveProgress {
    index: usize,
    count: usize,
    title: String,
    done: bool,
    failed: usize,
}

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

/// Folder video bawaan aplikasi di Android (terhapus saat dicopot).
fn app_folder(app: &AppHandle) -> Option<PathBuf> {
    if !cfg!(target_os = "android") {
        return None;
    }
    app.path().video_dir().ok()
}

fn inside(v: &Video, dir: &Path) -> bool {
    Path::new(&v.file_path).starts_with(dir) || v.files.iter().any(|f| Path::new(&f.file_path).starts_with(dir))
}

pub fn location(app: &AppHandle) -> AppResult<Location> {
    let st = state(app);
    let dir = st.settings().download_dir;
    let Some(old) = app_folder(app) else { return Ok(Location { dir, safe: true, at_risk: 0 }) };
    let at_risk = st.db.list_videos(&VideoQuery::default())?.iter().filter(|v| inside(v, &old)).count();
    Ok(Location { safe: !Path::new(&dir).starts_with(&old), dir, at_risk })
}

/// Memakai `Movies/TontonanKu`. Dengan `ask`, izin diminta dulu bila belum ada; tanpa itu
/// (saat aplikasi dibuka) hanya dipakai bila izinnya sudah ada. Video yang masih di folder
/// lama dipindahkan ke sana.
pub async fn use_movies(app: &AppHandle, ask: bool) -> AppResult<Location> {
    if app_folder(app).is_none() {
        return location(app);
    }
    let access = crate::android::storage_access(app, ask).await?;
    if access.granted && access.movies_dir.is_absolute() {
        let app = app.clone();
        return tauri::async_runtime::spawn_blocking(move || {
            switch(&app, &access.movies_dir.join(FOLDER))?;
            location(&app)
        })
        .await
        .map_err(|e| AppError::Other(e.to_string()))?;
    }
    location(app)
}

fn switch(app: &AppHandle, target: &Path) -> AppResult<()> {
    let st = state(app);
    std::fs::create_dir_all(target).map_err(|e| AppError::Other(format!("Folder {} tidak bisa dibuat: {e}", target.display())))?;
    // Galeri HP tidak perlu dipenuhi video dan thumbnail dari sini; di pengelola berkas tetap terlihat.
    let _ = std::fs::write(target.join(".nomedia"), b"");
    library::allow_dir(app, target);
    let mut s = st.settings();
    if Path::new(&s.download_dir) != target {
        s.download_dir = target.to_string_lossy().into_owned();
        st.db.save_settings(&s)?;
        st.set_settings(s);
    }
    let Some(old) = app_folder(app) else { return Ok(()) };
    if MOVING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let result = move_all(app, &old, target);
    MOVING.store(false, Ordering::SeqCst);
    result
}

fn move_all(app: &AppHandle, old: &Path, target: &Path) -> AppResult<()> {
    let st = state(app);
    let videos: Vec<Video> = st.db.list_videos(&VideoQuery::default())?.into_iter().filter(|v| inside(v, old)).collect();
    if videos.is_empty() {
        return Ok(());
    }
    // Folder unduhan lama bernama sama ("…/Movies/TontonanKu"), jadi isinya langsung di bawah target.
    let root = old.join(FOLDER);
    let count = videos.len();
    let mut failed = 0;
    for (i, v) in videos.iter().enumerate() {
        let emit = |done: bool, failed: usize| {
            let _ = app.emit(EVENT_MOVE, MoveProgress { index: i + 1, count, title: v.title.clone(), done, failed });
        };
        emit(false, failed);
        if let Err(e) = move_video(&st.db, v, if Path::new(&v.file_path).starts_with(&root) { &root } else { old }, target) {
            log::warn!("gagal memindah {}: {e}", v.title);
            failed += 1;
        }
        if i + 1 == count {
            emit(true, failed);
        }
    }
    let _ = app.emit(library::EVENT_LIBRARY_CHANGED, "pindah");
    if failed == count {
        return Err(AppError::Other("Video belum bisa dipindah. Periksa ruang penyimpanan HP, lalu coba lagi.".into()));
    }
    Ok(())
}

/// Penyimpanan bersama Android menolak karakter ini di nama berkas. Diganti satu per satu
/// (bukan dipotong), supaya semua berkas satu video tetap berawalan nama yang sama.
fn portable(name: &str) -> String {
    name.chars().map(|c| if c.is_control() || "<>:\"\\|?*".contains(c) { '_' } else { c }).collect()
}

fn destination(file: &Path, from: &Path, to: &Path, attempt: usize) -> Option<PathBuf> {
    let rel = file.strip_prefix(from).ok()?;
    let mut out = to.to_path_buf();
    if attempt > 0 {
        out.push(format!("Pindahan {attempt}"));
    }
    for part in rel.components() {
        if let Component::Normal(n) = part {
            out.push(portable(&n.to_string_lossy()));
        }
    }
    Some(out)
}

/// Memindahkan semua berkas satu video lalu mencatat tempat barunya. Berkas lama baru
/// dihapus setelah database diperbarui, jadi video tidak hilang bila terputus di tengah.
fn move_video(db: &Db, v: &Video, from: &Path, to: &Path) -> AppResult<()> {
    let files: Vec<PathBuf> = crate::manage::related_files(v).into_iter().filter(|f| f.starts_with(from)).collect();
    if files.is_empty() {
        return Ok(());
    }
    let plan = (0..1000)
        .map(|n| files.iter().filter_map(|f| Some((f.clone(), destination(f, from, to, n)?))).collect::<Vec<_>>())
        .find(|p| p.iter().all(|(_, d)| !d.exists()))
        .ok_or_else(|| AppError::Other("Tidak ada nama berkas yang tersedia.".into()))?;
    let undo = |n: usize| {
        for (_, d) in plan.iter().take(n) {
            let _ = std::fs::remove_file(d);
        }
    };
    for (i, (src, dest)) in plan.iter().enumerate() {
        if let Err(e) = copy_checked(src, dest) {
            undo(i + 1);
            return Err(e);
        }
    }
    let map: Vec<(String, String)> =
        plan.iter().map(|(a, b)| (a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned())).collect();
    if let Err(e) = db.replace_paths(&v.id, &map) {
        undo(plan.len());
        return Err(e);
    }
    for (src, _) in &plan {
        let _ = std::fs::remove_file(src);
        if let Some(dir) = src.parent().filter(|d| *d != from) {
            let _ = std::fs::remove_dir(dir); // Hanya berhasil bila sudah kosong.
        }
    }
    Ok(())
}

fn copy_checked(src: &Path, dest: &Path) -> AppResult<()> {
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)?;
        let size = std::fs::metadata(src)?.len();
        if fs4::available_space(dir).map(|free| free < size + 50 * 1024 * 1024).unwrap_or(false) {
            return Err(AppError::DiskFull("Ruang penyimpanan HP tidak cukup untuk memindah video.".into()));
        }
    }
    let n = std::fs::copy(src, dest)?;
    if n != std::fs::metadata(src)?.len() || std::fs::metadata(dest)?.len() != n {
        return Err(AppError::Other("Berkas tidak tersalin utuh.".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_video_with_companions() {
        let root = std::env::temp_dir().join(format!("ttk-pindah-{}", uuid::Uuid::new_v4()));
        let (old, new) = (root.join("lama/TontonanKu"), root.join("baru/TontonanKu"));
        let dir = old.join("Kanal: Satu");
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("Apa? [a].mp4");
        for (ext, body) in [("mp4", "video"), ("jpg", "gambar"), ("id.vtt", "teks"), ("info.json", "{}")] {
            std::fs::write(dir.join(format!("Apa? [a].{ext}")), body).unwrap();
        }
        std::fs::write(dir.join("lain.mp4"), "lain").unwrap();
        let p = |ext: &str| dir.join(format!("Apa? [a].{ext}")).to_string_lossy().into_owned();
        let v: Video = serde_json::from_value(serde_json::json!({
            "id": "a", "sourceUrl": "", "title": "Apa?", "channel": "", "channelId": "", "description": "", "duration": 1.0,
            "width": null, "height": 720, "filesize": 5, "filePath": p("mp4"), "thumbnailPath": p("jpg"),
            "subtitles": [{ "lang": "id", "path": p("id.vtt") }], "audioOnly": false, "uploadDate": null, "downloadedAt": 1,
            "lastPosition": 0.0, "lastPlayedAt": null, "favorite": false,
            "files": [{ "label": "720p", "width": null, "height": 720, "filePath": p("mp4"), "filesize": 5, "vcodec": null, "acodec": null, "fps": null, "createdAt": 1 }],
        }))
        .unwrap();
        let db = Db::open(&root.join("x.db")).unwrap();
        db.upsert_video(&v).unwrap();
        // Nama yang sama sudah dipakai di tujuan: tidak boleh tertimpa.
        std::fs::create_dir_all(new.join("Kanal_ Satu")).unwrap();
        std::fs::write(new.join("Kanal_ Satu/Apa_ [a].jpg"), "milik lain").unwrap();

        move_video(&db, &v, &old, &new).unwrap();
        let moved = db.get_video("a").unwrap();
        let file = PathBuf::from(&moved.file_path);
        assert_eq!(file, new.join("Pindahan 1/Kanal_ Satu/Apa_ [a].mp4"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "video");
        assert_eq!(moved.files[0].file_path, moved.file_path);
        assert_eq!(std::fs::read_to_string(moved.thumbnail_path.unwrap()).unwrap(), "gambar");
        assert!(Path::new(&moved.subtitles[0].path).is_file());
        assert!(crate::downloader::ytdlp::info_path(&file).is_file());
        assert!(!main.exists());
        assert!(dir.join("lain.mp4").exists(), "berkas lain tidak disentuh");
        assert_eq!(std::fs::read_to_string(new.join("Kanal_ Satu/Apa_ [a].jpg")).unwrap(), "milik lain");
        let _ = std::fs::remove_dir_all(root);
    }
}
