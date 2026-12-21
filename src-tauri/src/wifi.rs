//! Unduhan hanya di Wi-Fi pilihan.
//!
//! Pengguna mencentang nama Wi-Fi tersimpan di Pengaturan. Bila daftar kosong,
//! semua jaringan boleh. Saat tersambung ke Wi-Fi di luar daftar, semua unduhan
//! (termasuk dari langganan) dijeda, kecuali yang dilanjutkan manual. Saat kembali
//! ke Wi-Fi pilihan, unduhan yang dijeda langsung lanjut.
//!
//! Nama Wi-Fi dibaca tiap beberapa detik. macOS (CoreWLAN) dan Windows 11 24H2+
//! (netsh) hanya memberi nama Wi-Fi bila aplikasi diberi izin lokasi; bila nama
//! tidak bisa dibaca, unduhan tidak dijeda dan Pengaturan menampilkan cara memberi izin.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

pub const EVENT_STATUS: &str = "network://status";

/// Hasil membaca Wi-Fi yang sedang dipakai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading {
    /// Tersambung ke Wi-Fi dengan nama ini.
    Ssid(String),
    /// Tidak memakai Wi-Fi (kabel, atau tidak tersambung).
    NoWifi,
    /// Nama Wi-Fi disembunyikan sistem karena izin lokasi belum diberikan.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    NeedsPermission,
    /// Sistem ini tidak didukung atau alat bawaan gagal dijalankan.
    Unknown,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NetStatus {
    /// Nama Wi-Fi yang sedang dipakai, bila terbaca.
    pub ssid: Option<String>,
    /// "wifi" | "none" | "permission" | "unknown"
    pub state: String,
    /// `true` bila pengguna memilih setidaknya satu Wi-Fi.
    pub restricted: bool,
    /// Unduhan boleh berjalan di jaringan ini.
    pub allowed: bool,
}

impl Default for NetStatus {
    fn default() -> Self {
        NetStatus { ssid: None, state: "unknown".into(), restricted: false, allowed: true }
    }
}

static STATUS: Mutex<Option<NetStatus>> = Mutex::new(None);
static WAKE: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Status terakhir yang diketahui (boleh semua sampai pembacaan pertama selesai).
pub fn status() -> NetStatus {
    STATUS.lock().ok().and_then(|s| s.clone()).unwrap_or_default()
}

/// `true` bila unduhan otomatis boleh berjalan sekarang.
pub fn downloads_allowed() -> bool {
    status().allowed
}

/// Menilai apakah unduhan boleh berjalan. Nama dibandingkan tanpa beda huruf besar/kecil.
/// Bila nama Wi-Fi tidak terbaca (izin, kabel, sistem lain), unduhan tidak dihalangi.
pub fn evaluate(reading: &Reading, allowed_list: &[String]) -> NetStatus {
    let restricted = !allowed_list.is_empty();
    let (ssid, state) = match reading {
        Reading::Ssid(s) => (Some(s.clone()), "wifi"),
        Reading::NoWifi => (None, "none"),
        Reading::NeedsPermission => (None, "permission"),
        Reading::Unknown => (None, "unknown"),
    };
    let allowed = match (&ssid, restricted) {
        (_, false) => true,
        (Some(s), true) => allowed_list.iter().any(|a| a.trim().eq_ignore_ascii_case(s.trim())),
        (None, true) => true,
    };
    NetStatus { ssid, state: state.into(), restricted, allowed }
}

/// Minta pemantau membaca ulang sekarang (mis. setelah pengaturan diubah).
pub fn refresh() {
    WAKE.notify_one();
}

async fn tick(app: &AppHandle) {
    let reading = tauri::async_runtime::spawn_blocking(current).await.unwrap_or(Reading::Unknown);
    let list = app.state::<AppState>().settings().wifi_allowed;
    let next = evaluate(&reading, &list);
    let prev = {
        let mut cur = STATUS.lock().unwrap_or_else(|p| p.into_inner());
        let prev = cur.clone();
        *cur = Some(next.clone());
        prev
    };
    if prev.as_ref() != Some(&next) {
        let _ = app.emit(EVENT_STATUS, &next);
    }
    let was_allowed = prev.map(|p| p.allowed).unwrap_or(true);
    if !next.allowed && was_allowed {
        crate::downloader::pause_for_network(app);
    }
    if next.allowed {
        // Juga saat aplikasi baru dibuka: unduhan yang dijeda kemarin langsung lanjut.
        crate::downloader::resume_for_network(app);
    }
}

pub fn start_monitor(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tick(&app).await;
            let _ = tokio::time::timeout(Duration::from_secs(8), WAKE.notified()).await;
        }
    });
}

// ---------- Membaca Wi-Fi ----------

fn run(cmd: &str, args: &[&str]) -> Option<(bool, String)> {
    let mut c = std::process::Command::new(cmd);
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Tanpa jendela konsol yang berkedip.
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().ok()?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Some((out.status.success(), text))
}

/// `netsh wlan show interfaces`: baris `SSID : nama` (bukan BSSID).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_netsh_interfaces(text: &str) -> Reading {
    let lower = text.to_lowercase();
    if lower.contains("location permission") || lower.contains("ms-settings:privacy-location") {
        return Reading::NeedsPermission;
    }
    for line in text.lines() {
        let Some((k, v)) = line.split_once(':') else { continue };
        if k.trim() == "SSID" {
            let v = v.trim();
            return if v.is_empty() { Reading::NoWifi } else { Reading::Ssid(v.to_string()) };
        }
    }
    Reading::NoWifi
}

/// `netsh wlan show profiles`: baris berindentasi `<label> : nama` di bawah judul profil.
/// Labelnya mengikuti bahasa Windows, jadi yang dipakai hanya bentuk barisnya.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_netsh_profiles(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        if !line.starts_with("    ") {
            continue;
        }
        let Some((_, v)) = line.split_once(" : ") else { continue };
        let v = v.trim();
        if !v.is_empty() && !out.iter().any(|x| x == v) {
            out.push(v.to_string());
        }
    }
    out
}

/// `networksetup -listpreferredwirelessnetworks en0`: baris pertama judul, sisanya nama berindentasi tab.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_networksetup_preferred(text: &str) -> Vec<String> {
    text.lines()
        .skip(1)
        .filter(|l| l.starts_with('\t') || l.starts_with(' '))
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

#[cfg(target_os = "macos")]
mod mac {
    use super::Reading;
    use objc2::rc::Retained;
    use objc2_core_location::{CLAuthorizationStatus, CLLocationManager};
    use objc2_core_wlan::CWWiFiClient;
    use std::sync::Mutex;

    struct Holder(#[allow(dead_code)] Retained<CLLocationManager>);
    // Hanya disimpan supaya tidak dilepas selama dialog izin tampil.
    unsafe impl Send for Holder {}
    static MANAGER: Mutex<Option<Holder>> = Mutex::new(None);

    #[allow(deprecated)]
    pub fn authorized() -> Option<bool> {
        let st = unsafe { CLLocationManager::authorizationStatus_class() };
        if st == CLAuthorizationStatus::NotDetermined {
            return None;
        }
        Some(st == CLAuthorizationStatus::AuthorizedAlways || st == CLAuthorizationStatus::AuthorizedWhenInUse)
    }

    /// Menampilkan dialog izin lokasi macOS. Harus dipanggil di thread utama.
    pub fn request_permission() {
        let mut m = MANAGER.lock().unwrap_or_else(|p| p.into_inner());
        let mgr = unsafe { CLLocationManager::new() };
        unsafe { mgr.requestWhenInUseAuthorization() };
        *m = Some(Holder(mgr));
    }

    pub fn current() -> Reading {
        let client = unsafe { CWWiFiClient::sharedWiFiClient() };
        let Some(iface) = (unsafe { client.interface() }) else { return Reading::NoWifi };
        if let Some(s) = unsafe { iface.ssid() } {
            return Reading::Ssid(s.to_string());
        }
        // Tanpa izin lokasi, macOS 14+ menyembunyikan nama Wi-Fi (ssid = nil).
        if !unsafe { iface.powerOn() } {
            return Reading::NoWifi;
        }
        let associated = unsafe { iface.rssiValue() } != 0 || unsafe { iface.transmitRate() } > 0.0;
        if !associated {
            return Reading::NoWifi;
        }
        if authorized() == Some(true) { Reading::Unknown } else { Reading::NeedsPermission }
    }

    pub fn saved() -> Vec<String> {
        let client = unsafe { CWWiFiClient::sharedWiFiClient() };
        let Some(iface) = (unsafe { client.interface() }) else { return vec![] };
        let mut out = Vec::new();
        if let Some(conf) = unsafe { iface.configuration() } {
            let profiles = unsafe { conf.networkProfiles() };
            for i in 0..profiles.count() {
                let p = profiles.objectAtIndex(i);
                if let Some(s) = unsafe { p.ssid() } {
                    out.push(s.to_string());
                }
            }
        }
        // Tanpa izin lokasi daftar di atas bisa kosong: coba alat bawaan macOS.
        if out.is_empty() {
            let dev = unsafe { iface.interfaceName() }.map(|n| n.to_string()).unwrap_or_else(|| "en0".into());
            if let Some((_, text)) = super::run("/usr/sbin/networksetup", &["-listpreferredwirelessnetworks", &dev]) {
                out = super::parse_networksetup_preferred(&text);
            }
        }
        out
    }
}

/// Wi-Fi yang sedang dipakai.
pub fn current() -> Reading {
    #[cfg(target_os = "macos")]
    {
        mac::current()
    }
    #[cfg(windows)]
    {
        match run("netsh", &["wlan", "show", "interfaces"]) {
            Some((_, text)) => parse_netsh_interfaces(&text),
            None => Reading::Unknown,
        }
    }
    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
        match run("nmcli", &["-t", "-f", "active,ssid", "dev", "wifi"]) {
            Some((true, text)) => text
                .lines()
                .find_map(|l| l.strip_prefix("yes:").or_else(|| l.strip_prefix("ya:")))
                .map(|s| Reading::Ssid(s.replace("\\:", ":")))
                .unwrap_or(Reading::NoWifi),
            _ => Reading::Unknown,
        }
    }
}

/// Nama Wi-Fi yang tersimpan di komputer ini.
pub fn saved_networks() -> Vec<String> {
    #[cfg(target_os = "macos")]
    let mut list = mac::saved();
    #[cfg(windows)]
    let mut list = run("netsh", &["wlan", "show", "profiles"]).map(|(_, t)| parse_netsh_profiles(&t)).unwrap_or_default();
    #[cfg(all(not(target_os = "macos"), not(windows)))]
    let mut list: Vec<String> = run("nmcli", &["-t", "-f", "name,type", "connection", "show"])
        .map(|(_, t)| {
            t.lines()
                .filter_map(|l| l.rsplit_once(':'))
                .filter(|(_, ty)| ty.contains("wireless"))
                .map(|(n, _)| n.replace("\\:", ":"))
                .collect()
        })
        .unwrap_or_default();
    // Wi-Fi yang sedang dipakai selalu ada di daftar.
    if let Reading::Ssid(s) = current() {
        if !list.iter().any(|x| x == &s) {
            list.insert(0, s);
        }
    }
    list.sort_by_key(|s| s.to_lowercase());
    list.dedup();
    list
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiInfo {
    pub status: NetStatus,
    pub saved: Vec<String>,
    /// "mac" | "windows" | "linux"
    pub platform: String,
}

pub fn info(app: &AppHandle) -> WifiInfo {
    let reading = current();
    let list = app.state::<AppState>().settings().wifi_allowed;
    let platform = if cfg!(target_os = "macos") {
        "mac"
    } else if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "android") {
        "android"
    } else {
        "linux"
    };
    WifiInfo { status: evaluate(&reading, &list), saved: saved_networks(), platform: platform.into() }
}

/// Minta izin lokasi (macOS: dialog sistem) atau buka pengaturan lokasi (Windows).
pub fn request_permission(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        if mac::authorized() == Some(false) {
            // Sudah pernah ditolak: dialog tidak muncul lagi, buka Pengaturan Sistem.
            let _ = run("/usr/bin/open", &["x-apple.systempreferences:com.apple.preference.security?Privacy_LocationServices"]);
        } else {
            let _ = app.run_on_main_thread(mac::request_permission);
        }
    }
    #[cfg(windows)]
    {
        let _ = app;
        let _ = run("explorer", &["ms-settings:privacy-location"]);
    }
    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
        let _ = app;
    }
    refresh();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_whitelist() {
        let list = vec!["Rumah".to_string(), "Kantor 5G".to_string()];
        assert!(evaluate(&Reading::Ssid("rumah".into()), &list).allowed);
        assert!(!evaluate(&Reading::Ssid("HP Andi".into()), &list).allowed);
        assert!(evaluate(&Reading::Ssid("HP Andi".into()), &[]).allowed);
        assert!(evaluate(&Reading::NoWifi, &list).allowed);
        let p = evaluate(&Reading::NeedsPermission, &list);
        assert!(p.allowed && p.restricted && p.state == "permission");
    }

    #[test]
    fn parses_netsh() {
        let iface = "\nThere is 1 interface on the system:\n\n    Name                   : Wi-Fi\n    State                  : connected\n    SSID                   : Rumah Kita\n    BSSID                  : aa:bb:cc:dd:ee:ff\n";
        assert_eq!(parse_netsh_interfaces(iface), Reading::Ssid("Rumah Kita".into()));
        let off = "\n    Name                   : Wi-Fi\n    State                  : disconnected\n";
        assert_eq!(parse_netsh_interfaces(off), Reading::NoWifi);
        let perm = "Network shell commands need location permission to access WLAN information.";
        assert_eq!(parse_netsh_interfaces(perm), Reading::NeedsPermission);
        let profiles = "Profiles on interface Wi-Fi:\n\nGroup policy profiles (read only)\n---------------------------------\n    <None>\n\nUser profiles\n-------------\n    All User Profile     : Rumah Kita\n    All User Profile     : Kantor : Lt 2\n    Semua Profil Pengguna : Kafe\n";
        assert_eq!(parse_netsh_profiles(profiles), vec!["Rumah Kita", "Kantor : Lt 2", "Kafe"]);
    }

    #[test]
    fn parses_networksetup() {
        let t = "Preferred networks on en0:\n\tRumah Kita\n\tKantor\n";
        assert_eq!(parse_networksetup_preferred(t), vec!["Rumah Kita", "Kantor"]);
    }
}
