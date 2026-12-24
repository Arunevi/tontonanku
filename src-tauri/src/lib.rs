//! TontonanKu — aplikasi desktop untuk mengunduh video ke penyimpanan lokal
//! dan menontonnya kapan saja tanpa internet.

mod android;
mod backup;
mod background;
mod commands;
mod db;
mod downloader;
mod error;
mod lan;
mod library;
mod manage;
mod marks;
mod media;
mod net;
mod netif;
mod state;
mod storage;
mod subscriptions;
mod tools;
mod updater;
mod wifi;

use std::path::PathBuf;

use tauri::{Manager, RunEvent};

use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(android::init())
        .setup(|app| {
            let handle = app.handle();
            let data_dir = handle.path().app_data_dir()?;
            let db = db::Db::open(&data_dir.join("tontonanku.db"))?;
            // Alat pengunduh (yt-dlp, ffmpeg, Deno) diunduh ke sini saat pertama dibuka.
            tools::init(handle.path().app_local_data_dir()?.join("bin"));
            #[cfg(target_os = "android")]
            std::thread::spawn(|| {
                tools::android::clean_old_ytdlp();
                tools::android::prepare();
            });

            let default_dir: PathBuf = handle
                .path()
                .video_dir()
                .map(|d| d.join("TontonanKu"))
                .unwrap_or_else(|_| data_dir.join("Unduhan"));
            let mut settings = db.load_settings(&default_dir.to_string_lossy())?;
            if settings.device_name.is_empty() {
                settings.device_name = lan::default_device_name();
            }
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
            subscriptions::start_worker(handle);
            media::start_worker(handle);
            wifi::start_monitor(handle);
            tools::start_ytdlp_worker(handle);
            backup::start_worker(handle);
            background::start(handle);
            {
                let s = handle.state::<AppState>().settings();
                lan::apply(handle, s.lan_enabled, &s.device_name);
            }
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
            commands::read_clipboard,
            commands::video_marks,
            commands::refresh_video_marks,
            commands::take_shared,
            commands::ask_notifications,
            commands::player_state,
            commands::enter_pip,
            commands::storage_location,
            commands::use_safe_storage,
            commands::backup_now,
            commands::backup_found,
            commands::backup_restore_found,
            commands::backup_dismiss_found,
            commands::backup_export,
            commands::backup_import,
            commands::backup_missing,
            commands::backup_download_missing,
            commands::backup_forget_missing,
            commands::rename_video,
            commands::import_files,
            commands::convert_video,
            commands::wifi_info,
            commands::wifi_status,
            commands::wifi_request_permission,
            commands::resume_downloads,
            commands::storage_overview,
            commands::delete_orphan_files,
            commands::list_subscriptions,
            commands::add_subscription,
            commands::update_subscription,
            commands::delete_subscription,
            commands::check_subscriptions,
            commands::subscription_items,
            commands::download_subscription_item,
            commands::skip_subscription_item,
            commands::lan_status,
            commands::lan_search,
            commands::lan_permission,
            commands::lan_open_settings,
            commands::lan_share,
            commands::lan_accept_offer,
            commands::lan_decline_offer,
            commands::party_start,
            commands::party_update,
            commands::party_end,
            commands::party_join,
            commands::party_poll,
            commands::party_control,
            commands::party_leave,
        ])
        .build(tauri::generate_context!())
        .expect("gagal memulai TontonanKu");

    app.run(|handle, event| {
        if let RunEvent::ExitRequested { .. } = event {
            downloader::shutdown(handle);
            let _ = backup::auto_save(handle, true);
            lan::leave();
            lan::apply(handle, false, "");
        }
    });
}
