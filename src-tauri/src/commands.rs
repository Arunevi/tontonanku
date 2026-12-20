//! Perintah yang dipanggil dari frontend lewat `invoke`.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::db::{Collection, Settings, Video, VideoQuery};
use crate::downloader::{self, ytdlp::Entry, DownloadJob, EnqueueResult, InspectResult, Quality};
use crate::error::{AppError, AppResult};
use crate::library;
use crate::state::AppState;

// ---------- Unduhan ----------

/// Membaca URL dan mengembalikan daftar video di dalamnya (belum diunduh).
#[tauri::command]
pub async fn inspect_url(app: AppHandle, url: String) -> AppResult<InspectResult> {
    downloader::inspect(&app, &url).await
}

#[tauri::command]
pub fn add_downloads(app: AppHandle, entries: Vec<Entry>, quality: Option<String>) -> AppResult<EnqueueResult> {
    let quality = {
        let st = app.state_ref();
        Quality::parse(&quality.unwrap_or_else(|| st.settings().default_quality))
    };
    downloader::enqueue(&app, entries, quality)
}

#[tauri::command]
pub fn cancel_all_downloads(app: AppHandle) -> AppResult<usize> {
    downloader::cancel_all(&app)
}

#[tauri::command]
pub fn list_downloads(state: State<'_, AppState>) -> Vec<DownloadJob> {
    state.downloads.list()
}

#[tauri::command]
pub fn cancel_download(app: AppHandle, id: String) -> AppResult<()> {
    downloader::cancel(&app, &id)
}

#[tauri::command]
pub fn retry_download(app: AppHandle, id: String) -> AppResult<()> {
    downloader::retry(&app, &id)
}

#[tauri::command]
pub fn clear_finished_downloads(app: AppHandle) {
    downloader::clear_finished(&app)
}

// ---------- Pustaka ----------

#[tauri::command]
pub fn list_videos(state: State<'_, AppState>, query: Option<VideoQuery>) -> AppResult<Vec<Video>> {
    state.db.list_videos(&query.unwrap_or_default())
}

#[tauri::command]
pub fn get_video(state: State<'_, AppState>, id: String) -> AppResult<Video> {
    state.db.get_video(&id)
}

#[tauri::command]
pub fn list_channels(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    state.db.list_channels()
}

#[tauri::command]
pub fn set_favorite(state: State<'_, AppState>, id: String, favorite: bool) -> AppResult<()> {
    state.db.set_favorite(&id, favorite)
}

#[tauri::command]
pub fn save_position(state: State<'_, AppState>, id: String, position: f64) -> AppResult<()> {
    state.db.save_position(&id, position.max(0.0))
}

#[tauri::command]
pub fn delete_video(app: AppHandle, state: State<'_, AppState>, id: String, delete_files: bool) -> AppResult<()> {
    let video = state.db.get_video(&id)?;
    if delete_files {
        library::delete_files(&video)?;
    }
    state.db.delete_video(&id)?;
    let _ = app.emit(library::EVENT_LIBRARY_CHANGED, &id);
    Ok(())
}

// ---------- Koleksi ----------

#[tauri::command]
pub fn list_collections(state: State<'_, AppState>) -> AppResult<Vec<Collection>> {
    state.db.list_collections()
}

fn clean_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::Other("Nama koleksi tidak boleh kosong.".into()));
    }
    Ok(name.chars().take(80).collect())
}

#[tauri::command]
pub fn create_collection(state: State<'_, AppState>, name: String) -> AppResult<i64> {
    state.db.create_collection(&clean_name(&name)?)
}

#[tauri::command]
pub fn rename_collection(state: State<'_, AppState>, id: i64, name: String) -> AppResult<()> {
    state.db.rename_collection(id, &clean_name(&name)?)
}

#[tauri::command]
pub fn delete_collection(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.db.delete_collection(id)
}

#[tauri::command]
pub fn set_in_collection(
    state: State<'_, AppState>,
    collection_id: i64,
    video_id: String,
    present: bool,
) -> AppResult<()> {
    state.db.set_in_collection(collection_id, &video_id, present)
}

// ---------- Pengaturan ----------

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings()
}

#[tauri::command]
pub fn update_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> AppResult<Settings> {
    let mut s = settings;
    s.max_parallel = s.max_parallel.clamp(1, 6);
    if !matches!(s.default_quality.as_str(), "best" | "1080p" | "720p" | "audio") {
        s.default_quality = "best".into();
    }
    if !matches!(s.theme.as_str(), "dark" | "light") {
        s.theme = "dark".into();
    }
    let dir = PathBuf::from(&s.download_dir);
    if !dir.is_absolute() {
        return Err(AppError::Other("Folder penyimpanan harus berupa path lengkap.".into()));
    }
    std::fs::create_dir_all(&dir)?;
    library::allow_dir(&app, &dir);
    state.db.save_settings(&s)?;
    state.set_settings(s.clone());
    // Jumlah unduhan paralel mungkin bertambah.
    downloader::pump(&app);
    Ok(s)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInfo {
    pub ytdlp_version: Option<String>,
    pub ffmpeg_found: bool,
    pub deno_found: bool,
}

#[tauri::command]
pub async fn tool_info(app: AppHandle) -> ToolInfo {
    let version = match downloader::ytdlp::command(&app) {
        Ok(cmd) => cmd
            .arg("--version")
            .output()
            .await
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()),
        Err(_) => None,
    };
    let dir = downloader::ytdlp::sidecar_dir();
    let has = |name: &str| {
        dir.as_ref()
            .map(|d| d.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }).exists())
            .unwrap_or(false)
    };
    ToolInfo { ytdlp_version: version, ffmpeg_found: has("ffmpeg"), deno_found: has("deno") }
}

#[tauri::command]
pub async fn update_ytdlp(app: AppHandle) -> AppResult<String> {
    let out = downloader::ytdlp::command(&app)?.arg("-U").output().await?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        let last = stdout.lines().last().unwrap_or("yt-dlp sudah versi terbaru.").to_string();
        Ok(last)
    } else {
        let lines: Vec<String> = stderr.lines().chain(stdout.lines()).map(String::from).collect();
        Err(match downloader::ytdlp::classify_error(&lines) {
            AppError::YtDlp(m) => AppError::YtDlp(format!(
                "Gagal memperbarui yt-dlp. {m}"
            )),
            other => other,
        })
    }
}

/// Helper kecil agar bisa mengambil state dari AppHandle tanpa lifetime rumit.
trait StateRef {
    fn state_ref(&self) -> State<'_, AppState>;
}

impl StateRef for AppHandle {
    fn state_ref(&self) -> State<'_, AppState> {
        use tauri::Manager;
        self.state::<AppState>()
    }
}
