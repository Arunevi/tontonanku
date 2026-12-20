//! TontonanKu — aplikasi desktop untuk mengunduh video ke penyimpanan lokal
//! dan menontonnya kapan saja tanpa internet.

mod commands;
mod db;
mod downloader;
mod error;
mod library;
mod net;
mod state;
mod tools;
mod updater;

use std::path::PathBuf;

use tauri::{Manager, RunEvent};

use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle();
            let data_dir = handle.path().app_data_dir()?;
            let db = db::Db::open(&data_dir.join("tontonanku.db"))?;
            // Alat pengunduh (yt-dlp, ffmpeg, Deno) diunduh ke sini saat pertama dibuka.
            tools::init(handle.path().app_local_data_dir()?.join("bin"));

            let default_dir: PathBuf = handle
                .path()
                .video_dir()
                .map(|d| d.join("TontonanKu"))
                .unwrap_or_else(|_| data_dir.join("Unduhan"));
            let settings = db.load_settings(&default_dir.to_string_lossy())?;
            let _ = std::fs::create_dir_all(&settings.download_dir);
            library::allow_dir(handle, std::path::Path::new(&settings.download_dir));
            if let Ok(videos) = db.list_videos(&db::VideoQuery::default()) {
                library::allow_all(handle, &videos);
            }

            let state = AppState::new(db, settings);
            // Riwayat unduhan tetap ada setelah aplikasi ditutup.
            state.downloads.restore(&state.db);
            app.manage(state);
            downloader::subtitles::start_worker(handle);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::inspect_url,
            commands::add_downloads,
            commands::cancel_all_downloads,
            commands::list_downloads,
            commands::cancel_download,
            commands::retry_download,
            commands::clear_finished_downloads,
            commands::list_videos,
            commands::get_video,
            commands::list_channels,
            commands::set_favorite,
            commands::save_position,
            commands::delete_video,
            commands::delete_video_file,
            commands::available_heights,
            commands::inspect_video,
            commands::reveal_file,
            commands::subtitle_options,
            commands::download_subtitles,
            commands::list_subtitle_jobs,
            commands::retry_subtitle_job,
            commands::remove_subtitle_job,
            commands::list_collections,
            commands::create_collection,
            commands::move_collection,
            commands::rename_collection,
            commands::delete_collection,
            commands::set_in_collection,
            commands::reorder_videos,
            commands::reorder_collection,
            commands::get_settings,
            commands::update_settings,
            commands::tool_info,
            commands::update_ytdlp,
            commands::check_app_update,
            commands::tools_status,
            commands::install_tools,
            commands::install_app_update,
            commands::open_release_page,
        ])
        .build(tauri::generate_context!())
        .expect("gagal memulai TontonanKu");

    app.run(|handle, event| {
        if let RunEvent::ExitRequested { .. } = event {
            downloader::shutdown(handle);
        }
    });
}
