//! Perintah yang dipanggil dari frontend lewat `invoke`.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::db::{Collection, Settings, Subtitle, SubtitleJob, Video, VideoQuery};
use crate::downloader::{self, subtitles, ytdlp::Entry, DownloadJob, EnqueueResult, InspectResult, Quality};
use crate::error::{AppError, AppResult};
use crate::library;
use crate::state::AppState;

// ---------- Unduhan ----------

/// Membaca URL dan mengembalikan daftar video di dalamnya (belum diunduh).
#[tauri::command]
pub async fn inspect_url(app: AppHandle, url: String) -> AppResult<InspectResult> {
    downloader::inspect(&app, &url).await
}

/// `qualities` boleh berisi lebih dari satu (mis. `["720p", "1080p"]`): satu
/// pekerjaan dibuat untuk setiap kualitas. `quality` tunggal tetap diterima.
#[tauri::command]
pub fn add_downloads(
    app: AppHandle,
    entries: Vec<Entry>,
    quality: Option<String>,
    qualities: Option<Vec<String>>,
) -> AppResult<EnqueueResult> {
    let list: Vec<Quality> = match (qualities, quality) {
        (Some(qs), _) if !qs.is_empty() => qs.iter().map(|q| Quality::parse(q)).collect(),
        (_, Some(q)) => vec![Quality::parse(&q)],
        _ => vec![Quality::parse(&app.state_ref().settings().default_quality)],
    };
    downloader::enqueue(&app, entries, list)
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

/// Resolusi yang tersedia di sumber. Untuk video lama, dibaca dari `.info.json` lalu disimpan.
#[tauri::command]
pub fn available_heights(state: State<'_, AppState>, id: String) -> AppResult<Vec<u32>> {
    let video = state.db.get_video(&id)?;
    if !video.available_heights.is_empty() {
        return Ok(video.available_heights);
    }
    let info = downloader::ytdlp::read_info(std::path::Path::new(&video.file_path));
    let heights = downloader::ytdlp::heights_from_info(&info);
    if !heights.is_empty() {
        state.db.set_available_heights(&id, &heights)?;
    }
    Ok(heights)
}

/// Menghapus satu resolusi (berkas) dari video yang punya lebih dari satu berkas.
#[tauri::command]
pub fn delete_video_file(app: AppHandle, state: State<'_, AppState>, id: String, label: String) -> AppResult<()> {
    let file = state
        .db
        .get_file(&id, &label)?
        .ok_or_else(|| AppError::NotFound(format!("berkas {label}")))?;
    if !state.db.remove_file(&id, &label)? {
        return Err(AppError::Other(
            "Ini satu-satunya berkas video ini. Hapus videonya dari menu kartu kalau ingin membuangnya.".into(),
        ));
    }
    match std::fs::remove_file(&file.file_path) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let _ = app.emit(library::EVENT_LIBRARY_CHANGED, &id);
    Ok(())
}

/// Detail teknis semua berkas milik video (ukuran, codec, bitrate, dll.).
#[tauri::command]
pub async fn inspect_video(app: AppHandle, id: String) -> AppResult<library::Inspection> {
    let video = app.state_ref().db.get_video(&id)?;
    Ok(library::inspect(&app, &video).await)
}

/// Menampilkan berkas di Finder / Explorer. Hanya untuk berkas milik pustaka.
#[tauri::command]
pub fn reveal_file(state: State<'_, AppState>, id: String, path: String) -> AppResult<()> {
    let video = state.db.get_video(&id)?;
    let info = downloader::ytdlp::info_path(std::path::Path::new(&video.file_path));
    let known = video.files.iter().any(|f| f.file_path == path)
        || video.file_path == path
        || video.thumbnail_path.as_deref() == Some(path.as_str())
        || video.subtitles.iter().any(|s| s.path == path)
        || info.to_string_lossy() == path;
    if !known {
        return Err(AppError::NotFound("berkas di pustaka".into()));
    }
    library::reveal(std::path::Path::new(&path))
}

// ---------- Subtitle ----------

#[tauri::command]
pub fn subtitle_options(state: State<'_, AppState>, id: String) -> AppResult<Vec<subtitles::SubtitleOption>> {
    let video = state.db.get_video(&id)?;
    let info = downloader::ytdlp::read_info(std::path::Path::new(&video.file_path));
    Ok(subtitles::options_from_info(&info))
}

#[tauri::command]
pub async fn download_subtitles(app: AppHandle, id: String, langs: String) -> AppResult<Vec<Subtitle>> {
    let langs = langs.trim().to_string();
    if langs.is_empty() || langs.contains(char::is_whitespace) {
        return Err(AppError::Other("Bahasa subtitle tidak valid.".into()));
    }
    subtitles::download_now(&app, &id, &langs).await
}

#[tauri::command]
pub fn list_subtitle_jobs(state: State<'_, AppState>) -> AppResult<Vec<SubtitleJob>> {
    state.db.list_subtitle_jobs()
}

#[tauri::command]
pub async fn retry_subtitle_job(app: AppHandle, id: String, langs: String) -> AppResult<()> {
    subtitles::retry_now(&app, &id, &langs).await
}

#[tauri::command]
pub fn remove_subtitle_job(app: AppHandle, state: State<'_, AppState>, id: String, langs: String) -> AppResult<()> {
    state.db.remove_subtitle_job(&id, &langs)?;
    let _ = app.emit(subtitles::EVENT_SUBTITLES, &id);
    Ok(())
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
pub fn create_collection(state: State<'_, AppState>, name: String, parent_id: Option<i64>) -> AppResult<i64> {
    state.db.create_collection(&clean_name(&name)?, parent_id)
}

#[tauri::command]
pub fn move_collection(state: State<'_, AppState>, id: i64, parent_id: Option<i64>) -> AppResult<()> {
    state.db.move_collection(id, parent_id)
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

#[tauri::command]
pub fn reorder_videos(state: State<'_, AppState>, ids: Vec<String>) -> AppResult<()> {
    state.db.reorder_videos(&ids)
}

#[tauri::command]
pub fn reorder_collection(state: State<'_, AppState>, collection_id: i64, ids: Vec<String>) -> AppResult<()> {
    state.db.reorder_collection(collection_id, &ids)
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
    s.default_quality = Quality::parse(&s.default_quality).label();
    if !matches!(s.theme.as_str(), "dark" | "light") {
        s.theme = "dark".into();
    }
    let dir = PathBuf::from(&s.download_dir);
    if !dir.is_absolute() {
        return Err(AppError::Other("Folder penyimpanan harus berupa path lengkap.".into()));
    }
    std::fs::create_dir_all(&dir)?;
    library::allow_dir(&app, &dir);
    s.device_name = crate::lan::clean_device_name(&s.device_name);
    s.skip_segments.retain(|c| crate::marks::CATEGORIES.contains(&c.as_str()));
    state.db.save_settings(&s)?;
    state.set_settings(s.clone());
    crate::lan::apply(&app, s.lan_enabled, &s.device_name);
    // Daftar Wi-Fi pilihan mungkin berubah.
    crate::wifi::refresh();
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
    let version = crate::tools::ytdlp_version(&app).await;
    use crate::tools::{path, Tool};
    ToolInfo {
        ytdlp_version: version,
        ffmpeg_found: path(Tool::Ffmpeg).is_some(),
        deno_found: path(Tool::Deno).is_some(),
    }
}

#[tauri::command]
pub async fn update_ytdlp(app: AppHandle) -> AppResult<String> {
    use crate::tools::{update_ytdlp, Channel};
    Ok(match update_ytdlp(&app, Channel::Stable).await? {
        Some(v) => format!("yt-dlp diperbarui ke versi {v}."),
        None => "yt-dlp sudah versi terbaru.".into(),
    })
}

// ---------- Alat pengunduh ----------

#[tauri::command]
pub fn tools_status() -> crate::tools::ToolsStatus {
    crate::tools::status()
}

/// Mengunduh alat yang belum ada (`force` = unduh ulang semuanya).
#[tauri::command]
pub async fn install_tools(app: AppHandle, force: Option<bool>) -> AppResult<crate::tools::ToolsStatus> {
    crate::tools::install(&app, force.unwrap_or(false)).await?;
    // ffmpeg baru siap: lengkapi thumbnail video yang belum punya.
    crate::media::kick();
    Ok(crate::tools::status())
}

// ---------- Pembaruan aplikasi ----------

#[tauri::command]
pub async fn check_app_update(app: AppHandle) -> AppResult<crate::updater::UpdateInfo> {
    crate::updater::check(&app).await
}

#[tauri::command]
pub async fn install_app_update(app: AppHandle) -> AppResult<()> {
    crate::updater::install(&app).await
}

#[tauri::command]
pub fn open_release_page(app: AppHandle) -> AppResult<()> {
    crate::updater::open_release_page(&app)
}

// ---------- Bab dan bagian sponsor ----------

/// Bab dan bagian sponsor yang sudah tersimpan (langsung, juga saat offline).
#[tauri::command]
pub async fn video_marks(app: AppHandle, id: String) -> AppResult<crate::marks::Marks> {
    blocking(move || crate::marks::get(&app, &id)).await
}

/// Sama, tetapi SponsorBlock diperiksa dulu bila sudah waktunya.
#[tauri::command]
pub async fn refresh_video_marks(app: AppHandle, id: String) -> AppResult<crate::marks::Marks> {
    blocking(move || crate::marks::refresh(&app, &id)).await
}

// ---------- Android: bagikan, notifikasi, dan pemutar ----------

/// Teks yang dibagikan ke TontonanKu dari aplikasi lain, atau kosong.
#[tauri::command]
pub async fn take_shared(app: AppHandle) -> AppResult<String> {
    if cfg!(target_os = "android") { crate::android::take_shared(&app).await } else { Ok(String::new()) }
}

#[tauri::command]
pub async fn ask_notifications(app: AppHandle) -> AppResult<()> {
    if cfg!(target_os = "android") { crate::android::ask_notifications(&app).await } else { Ok(()) }
}

/// Keadaan pemutar untuk layar kunci, notifikasi media, dan PiP Android. `true` bila ada PiP.
#[tauri::command]
pub async fn player_state(app: AppHandle, state: crate::android::PlayerState) -> AppResult<bool> {
    if cfg!(target_os = "android") { crate::android::player_state(&app, &state).await } else { Ok(false) }
}

#[tauri::command]
pub async fn enter_pip(app: AppHandle) -> AppResult<()> {
    if cfg!(target_os = "android") { crate::android::enter_pip(&app).await } else { Ok(()) }
}

// ---------- Clipboard ----------

/// Isi teks clipboard. Dibaca lewat sistem, bukan `navigator.clipboard` milik WebView yang
/// menampilkan tombol konfirmasi "Paste" di Mac dan ditolak di Android.
#[tauri::command]
pub async fn read_clipboard(app: AppHandle) -> AppResult<String> {
    #[cfg(target_os = "android")]
    return crate::android::read_clipboard(&app).await;
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        tauri::async_runtime::spawn_blocking(|| match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
            Ok(t) => Ok(t),
            Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
            Err(e) => Err(AppError::Other(format!("Clipboard tidak bisa dibaca: {e}"))),
        })
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
    }
}

// ---------- Penyimpanan aman (Android) dan cadangan ----------

#[tauri::command]
pub fn storage_location(app: AppHandle) -> AppResult<crate::storage::Location> {
    crate::storage::location(&app)
}

/// Pindah ke Movies/TontonanKu. `ask` = minta izinnya bila belum ada.
#[tauri::command]
pub async fn use_safe_storage(app: AppHandle, ask: bool) -> AppResult<crate::storage::Location> {
    crate::storage::use_movies(&app, ask).await
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| AppError::Other(e.to_string()))?
}

/// Tulis cadangan otomatis sekarang (dipanggil saat aplikasi disembunyikan).
#[tauri::command]
pub async fn backup_now(app: AppHandle) -> AppResult<bool> {
    blocking(move || crate::backup::auto_save(&app, true)).await
}

#[tauri::command]
pub async fn backup_found(app: AppHandle) -> AppResult<Option<crate::backup::FoundBackup>> {
    blocking(move || Ok(crate::backup::found(&app))).await
}

#[tauri::command]
pub async fn backup_restore_found(app: AppHandle) -> AppResult<crate::backup::RestoreResult> {
    blocking(move || crate::backup::restore_found(&app)).await
}

#[tauri::command]
pub async fn backup_dismiss_found(app: AppHandle) -> AppResult<()> {
    blocking(move || crate::backup::dismiss_found(&app)).await
}

/// Berkas sementara untuk pemilih dokumen Android (WebView tidak memberi path biasa di sana).
fn picker_file(app: &AppHandle) -> AppResult<PathBuf> {
    use tauri::Manager;
    let dir = app.path().app_cache_dir()?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("cadangan-pilihan.json"))
}

/// Menyimpan cadangan ke tempat pilihan pengguna. `path` dari dialog simpan di komputer;
/// di Android pemilihnya dibuka dari sini. `false` bila dibatalkan.
#[tauri::command]
pub async fn backup_export(app: AppHandle, path: Option<String>, name: String) -> AppResult<bool> {
    if cfg!(target_os = "android") {
        let tmp = picker_file(&app)?;
        let (a, t) = (app.clone(), tmp.clone());
        blocking(move || crate::backup::export_to(&a, &t)).await?;
        let saved = crate::android::save_document(&app, &tmp, &name).await;
        let _ = std::fs::remove_file(&tmp);
        return saved;
    }
    let Some(path) = path else { return Ok(false) };
    blocking(move || crate::backup::export_to(&app, std::path::Path::new(&path))).await?;
    Ok(true)
}

/// Memulihkan dari berkas pilihan pengguna. `None` bila dibatalkan.
#[tauri::command]
pub async fn backup_import(app: AppHandle, path: Option<String>) -> AppResult<Option<crate::backup::RestoreResult>> {
    if cfg!(target_os = "android") {
        let tmp = picker_file(&app)?;
        if !crate::android::open_document(&app, &tmp).await? {
            return Ok(None);
        }
        let t = tmp.clone();
        let result = blocking(move || crate::backup::restore_from(&app, &t)).await;
        let _ = std::fs::remove_file(&tmp);
        return result.map(Some);
    }
    let Some(path) = path else { return Ok(None) };
    blocking(move || crate::backup::restore_from(&app, std::path::Path::new(&path))).await.map(Some)
}

#[tauri::command]
pub fn backup_missing(app: AppHandle) -> AppResult<crate::backup::MissingInfo> {
    crate::backup::missing_info(&app)
}

#[tauri::command]
pub fn backup_download_missing(app: AppHandle) -> AppResult<usize> {
    crate::backup::download_missing(&app)
}

#[tauri::command]
pub fn backup_forget_missing(app: AppHandle) -> AppResult<()> {
    crate::backup::forget_missing(&app)
}

// ---------- Ganti nama, impor, penyimpanan ----------

#[tauri::command]
pub fn rename_video(app: AppHandle, id: String, title: String, rename_files: bool) -> AppResult<Video> {
    crate::manage::rename_video(&app, &id, &title, rename_files)
}

#[tauri::command]
pub async fn import_files(app: AppHandle, paths: Vec<String>, copy: bool) -> AppResult<crate::manage::ImportResult> {
    crate::manage::import_files(&app, paths, copy).await
}

#[tauri::command]
pub async fn wifi_info(app: AppHandle) -> AppResult<crate::wifi::WifiInfo> {
    tauri::async_runtime::spawn_blocking(move || crate::wifi::info(&app))
        .await
        .map_err(|e| AppError::Other(e.to_string()))
}

#[tauri::command]
pub fn wifi_status() -> crate::wifi::NetStatus {
    crate::wifi::status()
}

#[tauri::command]
pub fn wifi_request_permission(app: AppHandle) {
    crate::wifi::request_permission(&app);
}

/// Lanjutkan unduhan yang dijeda walau Wi-Fi bukan pilihan (`ids` kosong = semua).
#[tauri::command]
pub fn resume_downloads(app: AppHandle, ids: Vec<String>) -> usize {
    downloader::resume(&app, &ids)
}

#[tauri::command]
pub async fn convert_video(app: AppHandle, id: String, file_path: String) -> AppResult<Video> {
    crate::media::convert_existing(&app, &id, &file_path).await
}

#[tauri::command]
pub async fn storage_overview(app: AppHandle) -> AppResult<crate::manage::StorageOverview> {
    tauri::async_runtime::spawn_blocking(move || crate::manage::storage_overview(&app))
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}

#[tauri::command]
pub fn delete_orphan_files(app: AppHandle, paths: Vec<String>) -> AppResult<i64> {
    crate::manage::delete_orphans(&app, paths)
}

// ---------- Langganan ----------

#[tauri::command]
pub fn list_subscriptions(state: State<'_, AppState>) -> AppResult<Vec<crate::db::Subscription>> {
    state.db.list_subscriptions()
}

#[tauri::command]
pub async fn add_subscription(
    app: AppHandle,
    url: String,
    quality: String,
    auto_download: bool,
    backfill: Option<usize>,
) -> AppResult<crate::db::Subscription> {
    crate::subscriptions::add(&app, &url, &quality, auto_download, backfill.unwrap_or(0).min(20)).await
}

#[tauri::command]
pub fn update_subscription(app: AppHandle, state: State<'_, AppState>, id: i64, quality: String, auto_download: bool) -> AppResult<()> {
    state.db.update_subscription(id, &Quality::parse(&quality).label(), auto_download)?;
    let _ = app.emit(crate::subscriptions::EVENT_SUBSCRIPTIONS, ());
    Ok(())
}

#[tauri::command]
pub fn delete_subscription(app: AppHandle, state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.db.delete_subscription(id)?;
    let _ = app.emit(crate::subscriptions::EVENT_SUBSCRIPTIONS, ());
    Ok(())
}

/// Periksa satu langganan (`id`) atau semuanya. Mengembalikan jumlah video baru.
#[tauri::command]
pub async fn check_subscriptions(app: AppHandle, id: Option<i64>) -> AppResult<usize> {
    match id {
        Some(id) => crate::subscriptions::check_one(&app, id).await,
        None => crate::subscriptions::check_all(&app).await,
    }
}

#[tauri::command]
pub fn subscription_items(app: AppHandle, id: i64) -> AppResult<Vec<crate::db::SubscriptionItem>> {
    crate::subscriptions::items(&app, id)
}

#[tauri::command]
pub fn download_subscription_item(app: AppHandle, id: i64, video_id: String) -> AppResult<()> {
    crate::subscriptions::download_item(&app, id, &video_id)
}

#[tauri::command]
pub fn skip_subscription_item(app: AppHandle, id: i64, video_id: String) -> AppResult<()> {
    crate::subscriptions::skip_item(&app, id, &video_id)
}

// ---------- Jaringan lokal ----------

#[tauri::command]
pub fn lan_status() -> crate::lan::LanStatus {
    crate::lan::status()
}

/// Menyapa seluruh jaringan sekali lagi (daftar perangkat dibuka atau "Cari lagi").
#[tauri::command]
pub fn lan_search() {
    crate::lan::search()
}

/// Izin jaringan lokal Android 17+. Di sistem lain selalu `true`; macOS bertanya sendiri.
#[tauri::command]
pub async fn lan_permission(app: AppHandle, ask: bool) -> AppResult<bool> {
    if cfg!(target_os = "android") { crate::android::local_network(&app, ask).await } else { Ok(true) }
}

/// Membuka pengaturan sistem tempat izin jaringan lokal diatur.
#[tauri::command]
pub async fn lan_open_settings(app: AppHandle) -> AppResult<()> {
    if cfg!(target_os = "android") { crate::android::open_app_settings(&app).await } else { crate::lan::open_system_settings() }
}

#[tauri::command]
pub async fn lan_share(
    app: AppHandle,
    peer_id: String,
    video_ids: Vec<String>,
    collection_id: Option<i64>,
) -> AppResult<crate::lan::ShareResult> {
    tauri::async_runtime::spawn_blocking(move || crate::lan::share(&app, &peer_id, &video_ids, collection_id))
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}

#[tauri::command]
pub fn lan_accept_offer(app: AppHandle, offer_id: String) -> AppResult<()> {
    crate::lan::accept_offer(&app, &offer_id)
}

#[tauri::command]
pub fn lan_decline_offer(offer_id: String) {
    crate::lan::decline_offer(&offer_id)
}

#[tauri::command]
pub async fn party_start(
    app: AppHandle,
    video_id: String,
    peer_ids: Vec<String>,
    position: f64,
    paused: bool,
) -> AppResult<crate::lan::HostInfo> {
    tauri::async_runtime::spawn_blocking(move || crate::lan::host_start(&app, &video_id, &peer_ids, position, paused))
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}

#[tauri::command]
pub fn party_update(app: AppHandle, video_id: String, position: f64, paused: bool, rate: f64) -> AppResult<()> {
    crate::lan::host_update(&app, &video_id, position, paused, rate)
}

#[tauri::command]
pub fn party_end() {
    crate::lan::host_end()
}

#[tauri::command]
pub async fn party_join(party_id: String) -> AppResult<()> {
    tauri::async_runtime::spawn_blocking(move || crate::lan::join(&party_id))
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}

#[tauri::command]
pub async fn party_poll(app: AppHandle) -> AppResult<Option<crate::lan::PartyState>> {
    tauri::async_runtime::spawn_blocking(move || crate::lan::poll(&app))
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}

#[tauri::command]
pub async fn party_control(action: String, position: f64) -> AppResult<()> {
    tauri::async_runtime::spawn_blocking(move || crate::lan::control(&action, position))
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}

#[tauri::command]
pub async fn party_leave() {
    let _ = tauri::async_runtime::spawn_blocking(crate::lan::leave).await;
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
