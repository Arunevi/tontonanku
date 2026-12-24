//! Jembatan ke `TtkPlugin.kt`: hal yang hanya bisa dilakukan lewat Android sendiri.
//! Di sistem lain semua fungsi mengembalikan nilai netral, supaya pemanggilnya
//! tidak perlu `cfg` di mana-mana.

#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use serde::{Deserialize, Serialize};
use tauri::{plugin::TauriPlugin, AppHandle, Wry};

use crate::error::{AppError, AppResult};

/// Yang sedang diputar halaman web, diteruskan ke `PlaybackService.kt`. Waktu dalam detik.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    /// `false` = pemutar ditutup.
    pub active: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub artwork: Option<String>,
    pub position: f64,
    pub duration: f64,
    pub rate: f64,
    pub has_next: bool,
    /// Masuk PiP sendiri saat aplikasi ditinggalkan.
    pub auto_pip: bool,
    pub width: u32,
    pub height: u32,
    /// Letak video di layar: kiri, atas, kanan, bawah (piksel perangkat).
    pub rect: Option<[i32; 4]>,
}

#[cfg(target_os = "android")]
struct Handle(tauri::plugin::PluginHandle<Wry>);

pub fn init() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::new("ttk")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            {
                use tauri::Manager;
                let handle = _api.register_android_plugin("id.tontonanku.app", "TtkPlugin")?;
                _app.manage(Handle(handle));
            }
            Ok(())
        })
        .build()
}

#[cfg(target_os = "android")]
async fn call(app: &AppHandle, command: &str, args: serde_json::Value) -> AppResult<serde_json::Value> {
    use tauri::Manager;
    let handle = app.state::<Handle>().0.clone();
    handle.run_mobile_plugin_async(command, args).await.map_err(|e| AppError::Other(e.to_string()))
}

#[cfg(not(target_os = "android"))]
async fn call(_app: &AppHandle, command: &str, _args: serde_json::Value) -> AppResult<serde_json::Value> {
    Err(AppError::Other(format!("{command} hanya ada di Android.")))
}

fn text(v: &serde_json::Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_string()
}

pub async fn read_clipboard(app: &AppHandle) -> AppResult<String> {
    Ok(text(&call(app, "readClipboard", serde_json::json!({})).await?, "text"))
}

/// "started" | "denied" | "signature" (lihat `TtkPlugin.installApk`).
pub async fn install_apk(app: &AppHandle, path: &std::path::Path) -> AppResult<String> {
    Ok(text(&call(app, "installApk", serde_json::json!({ "path": path })).await?, "state"))
}

/// Menampilkan, memperbarui, atau menutup notifikasi unduhan (dan layanan latarnya).
pub async fn download_notice(app: &AppHandle, notice: &crate::background::Notice) -> AppResult<()> {
    let args = serde_json::to_value(notice).map_err(|e| AppError::Other(e.to_string()))?;
    call(app, "downloadNotice", args).await.map(|_| ())
}

/// Meminta izin notifikasi (Android 13+). Unduhan latar tetap jalan walau ditolak.
pub async fn ask_notifications(app: &AppHandle) -> AppResult<()> {
    call(app, "askNotifications", serde_json::json!({})).await.map(|_| ())
}

/// Keadaan pemutar untuk layar kunci, notifikasi media, dan PiP. `true` bila HP ini punya PiP.
pub async fn player_state(app: &AppHandle, state: &PlayerState) -> AppResult<bool> {
    let args = serde_json::to_value(state).map_err(|e| AppError::Other(e.to_string()))?;
    Ok(call(app, "playerState", args).await?["pip"].as_bool().unwrap_or(false))
}

/// Mengecilkan aplikasi menjadi jendela Picture in Picture.
pub async fn enter_pip(app: &AppHandle) -> AppResult<()> {
    call(app, "enterPip", serde_json::json!({})).await.map(|_| ())
}

/// Izin jaringan lokal (Android 17+): tanpa izin ini semua lalu lintas ke perangkat lain di
/// Wi-Fi yang sama ditahan, termasuk siaran penemuan. `ask` menampilkan pertanyaannya.
pub async fn local_network(app: &AppHandle, ask: bool) -> AppResult<bool> {
    let command = if ask { "requestLocalNetwork" } else { "localNetworkState" };
    Ok(call(app, command, serde_json::json!({})).await?["granted"].as_bool().unwrap_or(false))
}

/// Membuka halaman TontonanKu di Pengaturan Android (izin, setelah pertanyaannya ditolak).
pub async fn open_app_settings(app: &AppHandle) -> AppResult<()> {
    call(app, "openAppSettings", serde_json::json!({})).await.map(|_| ())
}

/// Teks yang dibagikan dari aplikasi lain (mis. YouTube → Bagikan), sekali ambil.
pub async fn take_shared(app: &AppHandle) -> AppResult<String> {
    Ok(text(&call(app, "takeShared", serde_json::json!({})).await?, "text"))
}

/// Izin menulis di folder Movies milik HP.
#[derive(Debug, Clone)]
pub struct StorageAccess {
    pub granted: bool,
    pub movies_dir: std::path::PathBuf,
}

fn access(v: serde_json::Value) -> StorageAccess {
    StorageAccess { granted: v["granted"].as_bool().unwrap_or(false), movies_dir: text(&v, "moviesDir").into() }
}

pub async fn storage_access(app: &AppHandle, ask: bool) -> AppResult<StorageAccess> {
    let command = if ask { "requestStorage" } else { "storageState" };
    Ok(access(call(app, command, serde_json::json!({})).await?))
}

/// Menyalin `path` ke tempat yang dipilih pengguna. `false` bila dibatalkan.
pub async fn save_document(app: &AppHandle, path: &std::path::Path, name: &str) -> AppResult<bool> {
    Ok(text(&call(app, "saveDocument", serde_json::json!({ "path": path, "name": name })).await?, "state") == "done")
}

/// Menyalin berkas yang dipilih pengguna ke `path`. `false` bila dibatalkan.
pub async fn open_document(app: &AppHandle, path: &std::path::Path) -> AppResult<bool> {
    Ok(text(&call(app, "openDocument", serde_json::json!({ "path": path })).await?, "state") == "done")
}
