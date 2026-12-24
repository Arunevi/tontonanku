//! Pembaruan aplikasi dari GitHub Releases (repo publik Arunevi/tontonanku).
//!
//! Tidak memakai plugin updater Tauri karena itu butuh kunci tanda tangan
//! khusus. Sebagai gantinya: rilis terbaru dibaca lewat API GitHub, berkas
//! .dmg/.exe untuk mesin ini diunduh (memakai `curl` bawaan sistem), lalu
//! dipasang menggantikan aplikasi lama dan aplikasi dibuka ulang.

use std::path::Path;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::error::{AppError, AppResult};

pub const REPO: &str = "Arunevi/tontonanku";
pub const EVENT_PROGRESS: &str = "update://progress";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: Option<String>,
    pub available: bool,
    pub notes: Option<String>,
    pub published_at: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub page_url: String,
    /// Bisa dipasang langsung dari aplikasi (ada berkas untuk mesin ini).
    pub installable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    downloaded: u64,
    total: Option<u64>,
    stage: String,
}

/// Membandingkan versi "x.y.z" (awalan "v" dan akhiran "-beta" diabaikan).
pub fn parse_version(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("")
        .split('.')
        .map(|p| p.parse::<u64>().unwrap_or(0))
        .collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let (mut a, mut b) = (parse_version(latest), parse_version(current));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

/// Memilih berkas rilis yang cocok untuk sistem dan arsitektur ini.
pub fn pick_asset<'a>(names: &[&'a str], os: &str, arch: &str) -> Option<&'a str> {
    let arch_tag = match arch {
        "aarch64" => "aarch64",
        _ => "x64",
    };
    names.iter().copied().find(|n| {
        let lower = n.to_ascii_lowercase();
        match os {
            "macos" => lower.ends_with(".dmg") && lower.contains(arch_tag),
            "windows" => lower.ends_with("-setup.exe") && lower.contains(arch_tag),
            "android" => lower.ends_with(".apk") && (lower.contains("arm64") || lower.contains("aarch64") || lower.contains("universal")),
            _ => false,
        }
    })
}

#[cfg(not(target_os = "android"))]
use crate::net::curl;

/// Android tidak punya `curl`; Python dari APK (yang dipakai yt-dlp) membaca API GitHub.
#[cfg(target_os = "android")]
fn fetch_latest() -> AppResult<serde_json::Value> {
    const SCRIPT: &str = r#"
import sys, urllib.request, urllib.error
req = urllib.request.Request(sys.argv[1], headers={"Accept": "application/vnd.github+json", "User-Agent": "TontonanKu-updater"})
try:
    sys.stdout.buffer.write(urllib.request.urlopen(req, timeout=20).read())
except urllib.error.HTTPError as e:
    sys.stderr.write(str(e.code)); sys.exit(2)
except Exception as e:
    sys.stderr.write("connect " + str(e)); sys.exit(1)
"#;
    let python = crate::tools::android::python()
        .filter(|_| crate::tools::android::ready())
        .ok_or_else(|| AppError::Other("Alat pengunduh masih disiapkan. Coba periksa pembaruan sebentar lagi.".into()))?;
    let out = std::process::Command::new(python)
        .envs(crate::tools::android::env())
        .args(["-c", SCRIPT, &format!("https://api.github.com/repos/{REPO}/releases/latest")])
        .output()
        .map_err(|e| AppError::Other(format!("Tidak bisa memeriksa pembaruan: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).to_lowercase();
        return Err(AppError::Other(if err.contains("404") {
            "Belum ada rilis yang diterbitkan.".into()
        } else if err.contains("connect") {
            "Tidak bisa terhubung ke GitHub. Periksa koneksi internet.".into()
        } else {
            "Gagal memeriksa pembaruan dari GitHub.".into()
        }));
    }
    serde_json::from_slice(&out.stdout).map_err(|_| AppError::Other("Jawaban GitHub tidak bisa dibaca.".into()))
}

#[cfg(not(target_os = "android"))]
fn fetch_latest() -> AppResult<serde_json::Value> {
    let out = curl()
        .args([
            "-fsSL",
            "--max-time",
            "20",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: TontonanKu-updater",
            &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        ])
        .output()
        .map_err(|e| AppError::Other(format!("Tidak bisa menjalankan curl: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).to_lowercase();
        return Err(AppError::Other(if err.contains("404") {
            "Belum ada rilis yang diterbitkan.".into()
        } else if err.contains("resolve") || err.contains("connect") {
            "Tidak bisa terhubung ke GitHub. Periksa koneksi internet.".into()
        } else {
            "Gagal memeriksa pembaruan dari GitHub.".into()
        }));
    }
    serde_json::from_slice(&out.stdout).map_err(|_| AppError::Other("Jawaban GitHub tidak bisa dibaca.".into()))
}

fn os_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "android") {
        "android"
    } else {
        "linux"
    }
}

fn info_from(app: &AppHandle, release: &serde_json::Value) -> (UpdateInfo, Option<String>) {
    let current = app.package_info().version.to_string();
    let latest = release["tag_name"].as_str().map(|t| t.trim_start_matches('v').to_string());
    let assets = release["assets"].as_array().cloned().unwrap_or_default();
    let names: Vec<&str> = assets.iter().filter_map(|a| a["name"].as_str()).collect();
    let picked = pick_asset(&names, os_name(), std::env::consts::ARCH);
    let asset = picked.and_then(|n| assets.iter().find(|a| a["name"].as_str() == Some(n)));
    let download_url = asset
        .and_then(|a| a["browser_download_url"].as_str())
        .filter(|u| u.starts_with(&format!("https://github.com/{REPO}/releases/download/")))
        .map(String::from);
    let available = latest.as_deref().map(|l| is_newer(l, &current)).unwrap_or(false);
    (
        UpdateInfo {
            current,
            available,
            notes: release["body"].as_str().map(String::from),
            published_at: release["published_at"].as_str().map(String::from),
            asset_name: picked.map(String::from),
            asset_size: asset.and_then(|a| a["size"].as_u64()),
            page_url: format!("https://github.com/{REPO}/releases/latest"),
            installable: download_url.is_some(),
            latest,
        },
        download_url,
    )
}

pub async fn check(app: &AppHandle) -> AppResult<UpdateInfo> {
    let release = tauri::async_runtime::spawn_blocking(fetch_latest)
        .await
        .map_err(|e| AppError::Other(e.to_string()))??;
    Ok(info_from(app, &release).0)
}

/// Sidik jari SHA-256 berkas rilis, bila GitHub memberikannya.
fn asset_sha256(release: &serde_json::Value, name: &str) -> Option<String> {
    release["assets"]
        .as_array()?
        .iter()
        .find(|a| a["name"].as_str() == Some(name))?["digest"]
        .as_str()?
        .strip_prefix("sha256:")
        .map(str::to_ascii_lowercase)
}

/// Program yang mengunduh `url` ke `dest`: `curl` di komputer, Python dari APK di Android.
fn downloader(url: &str, dest: &Path) -> AppResult<std::process::Command> {
    #[cfg(target_os = "android")]
    {
        const SCRIPT: &str = r#"
import shutil, sys, urllib.request
req = urllib.request.Request(sys.argv[1], headers={"User-Agent": "TontonanKu-updater"})
for attempt in range(3):
    try:
        with urllib.request.urlopen(req, timeout=60) as r, open(sys.argv[2], "wb") as f:
            shutil.copyfileobj(r, f, 262144)
        sys.exit(0)
    except OSError as e:
        sys.stderr.write(str(e) + "\n")
sys.exit(1)
"#;
        use crate::tools::android;
        let python = android::python()
            .filter(|_| android::ready())
            .ok_or_else(|| AppError::Other("Alat pengunduh masih disiapkan. Coba lagi sebentar lagi.".into()))?;
        let mut cmd = std::process::Command::new(python);
        cmd.envs(android::env()).args(["-c", SCRIPT, url]).arg(dest);
        Ok(cmd)
    }
    #[cfg(not(target_os = "android"))]
    {
        let mut cmd = curl();
        cmd.args(["-fsSL", "--retry", "3", "-H", "User-Agent: TontonanKu-updater", "-o"]).arg(dest).arg(url);
        Ok(cmd)
    }
}

fn sha256(path: &Path) -> AppResult<String> {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    let mut file = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn emit(app: &AppHandle, downloaded: u64, total: Option<u64>, stage: &str) {
    let _ = app.emit(EVENT_PROGRESS, Progress { downloaded, total, stage: stage.into() });
}

/// Mengunduh berkas rilis sambil melaporkan kemajuan.
async fn download(app: &AppHandle, url: &str, dest: &Path, total: Option<u64>) -> AppResult<()> {
    let mut child = downloader(url, dest)?
        .spawn()
        .map_err(|e| AppError::Other(format!("Unduhan pembaruan tidak bisa dimulai: {e}")))?;
    loop {
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                return Err(AppError::Other("Unduhan pembaruan gagal. Coba lagi nanti.".into()));
            }
            break;
        }
        let got = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
        emit(app, got, total, "Mengunduh");
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    let got = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
    if let Some(t) = total {
        if got != t {
            return Err(AppError::Other("Berkas pembaruan tidak lengkap. Coba lagi.".into()));
        }
    }
    emit(app, got, total, "Memasang");
    Ok(())
}

/// Folder bundle `.app` tempat aplikasi ini berjalan (macOS).
#[cfg(target_os = "macos")]
fn current_bundle() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().find(|p| p.extension().map(|e| e == "app").unwrap_or(false)).map(Path::to_path_buf)
}

#[cfg(target_os = "macos")]
fn sh_quote(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"))
}

#[cfg(target_os = "macos")]
fn install_macos(app: &AppHandle, dmg: &Path, work: &Path) -> AppResult<()> {
    let target = current_bundle().ok_or_else(|| AppError::Other("Lokasi aplikasi tidak ditemukan.".into()))?;
    let parent = target.parent().ok_or_else(|| AppError::Other("Lokasi aplikasi tidak ditemukan.".into()))?;
    let probe = parent.join(".tontonanku-update-test");
    if std::fs::write(&probe, b"").is_err() {
        // Tidak punya izin menulis ke folder aplikasi: buka DMG untuk dipasang manual.
        let _ = std::process::Command::new("open").arg(dmg).spawn();
        return Err(AppError::Other(format!(
            "Folder {} tidak bisa ditulis. Berkas pembaruan sudah dibuka; seret TontonanKu ke folder Applications.",
            parent.display()
        )));
    }
    let _ = std::fs::remove_file(&probe);

    let mnt = work.join("mnt");
    std::fs::create_dir_all(&mnt)?;
    let st = std::process::Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-quiet", "-mountpoint"])
        .arg(&mnt)
        .arg(dmg)
        .status()?;
    if !st.success() {
        return Err(AppError::Other("Berkas pembaruan (DMG) tidak bisa dibuka.".into()));
    }
    let new_app = std::fs::read_dir(&mnt)?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().map(|e| e == "app").unwrap_or(false))
        .ok_or_else(|| AppError::Other("Aplikasi tidak ditemukan di dalam DMG.".into()))?;

    let old = target.with_extension("app.old");
    let script = format!(
        "#!/bin/sh\n\
         while kill -0 {pid} 2>/dev/null; do sleep 0.3; done\n\
         rm -rf {old}\n\
         if mv {target} {old} && ditto {new} {target}; then rm -rf {old}; else rm -rf {target}; mv {old} {target}; fi\n\
         xattr -dr com.apple.quarantine {target} 2>/dev/null\n\
         hdiutil detach {mnt} -quiet -force\n\
         open {target}\n\
         rm -rf {work}\n",
        pid = std::process::id(),
        old = sh_quote(&old),
        target = sh_quote(&target),
        new = sh_quote(&new_app),
        mnt = sh_quote(&mnt),
        work = sh_quote(work),
    );
    let script_path = work.join("install.sh");
    std::fs::write(&script_path, script)?;
    std::process::Command::new("/bin/sh").arg(&script_path).spawn()?;
    quit_soon(app);
    Ok(())
}

#[cfg(windows)]
fn install_windows(app: &AppHandle, exe: &Path) -> AppResult<()> {
    // Penginstal NSIS menutup dan memasang ulang aplikasi; mode /P menampilkan progres saja.
    std::process::Command::new(exe).arg("/P").spawn()?;
    quit_soon(app);
    Ok(())
}

/// Menyerahkan APK ke pemasang bawaan Android; pengguna menekan "Update" di sana.
#[cfg(target_os = "android")]
async fn install_android(app: &AppHandle, apk: &Path) -> AppResult<()> {
    match crate::android::install_apk(app, apk).await?.as_str() {
        "started" => Ok(()),
        "signature" => Err(AppError::Other(
            "Versi baru ini memakai kunci tanda tangan yang berbeda, jadi Android tidak bisa memasangnya di atas versi sekarang. \
             Pastikan video tersimpan di folder Movies (Pengaturan → Penyimpanan aman), copot aplikasi, lalu pasang APK baru dari halaman rilis."
                .into(),
        )),
        _ => Err(AppError::Other(
            "Izinkan TontonanKu memasang aplikasi (\"Izinkan dari sumber ini\"), lalu tekan Perbarui lagi. Unduhannya tidak diulang.".into(),
        )),
    }
}

#[allow(dead_code)]
fn quit_soon(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(600)).await;
        app.exit(0);
    });
}

/// Mengunduh dan memasang versi terbaru, lalu membuka ulang aplikasi.
pub async fn install(app: &AppHandle) -> AppResult<()> {
    let release = tauri::async_runtime::spawn_blocking(fetch_latest)
        .await
        .map_err(|e| AppError::Other(e.to_string()))??;
    let (info, url) = info_from(app, &release);
    if !info.available {
        return Err(AppError::Other("TontonanKu sudah versi terbaru.".into()));
    }
    let (Some(url), Some(name)) = (url, info.asset_name.clone()) else {
        return Err(AppError::Other(
            "Rilis terbaru belum menyediakan berkas untuk perangkat ini. Unduh manual dari halaman rilis.".into(),
        ));
    };
    let work = app.path().app_cache_dir()?.join(format!("update-{}", info.latest.clone().unwrap_or_default()));
    let dest = work.join(&name);
    let digest = asset_sha256(&release, &name);
    // Android bisa menutup aplikasi saat izin memasang baru diberikan, jadi berkas yang
    // sudah terunduh utuh dipakai lagi tanpa mengunduh ulang.
    let cached = cfg!(target_os = "android") && digest.is_some() && dest.is_file() && sha256(&dest).ok() == digest;
    if !cached {
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work)?;
        download(app, &url, &dest, info.asset_size).await?;
        if let Some(want) = &digest {
            if &sha256(&dest)? != want {
                let _ = std::fs::remove_file(&dest);
                return Err(AppError::Other("Berkas pembaruan rusak saat diunduh. Coba lagi.".into()));
            }
        }
    }

    #[cfg(target_os = "macos")]
    return install_macos(app, &dest, &work);
    #[cfg(windows)]
    return install_windows(app, &dest);
    #[cfg(target_os = "android")]
    return install_android(app, &dest).await;
    #[allow(unreachable_code)]
    {
        let _ = dest;
        Err(AppError::Other("Pembaruan otomatis belum didukung di sistem ini.".into()))
    }
}

/// Membuka halaman rilis di peramban.
pub fn open_release_page(app: &AppHandle) -> AppResult<()> {
    let url = format!("https://github.com/{REPO}/releases/latest");
    if cfg!(target_os = "android") {
        use tauri_plugin_shell::ShellExt;
        #[allow(deprecated)]
        return app.shell().open(url, None).map_err(|e| AppError::Other(e.to_string()));
    }
    let mut cmd = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    cmd.arg(url).spawn().map(|_| ()).map_err(AppError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.2.0", "0.1.2"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(!is_newer("0.1.2", "0.1.2"));
        assert!(!is_newer("0.1.1", "0.1.2"));
        assert!(is_newer("0.1.10", "0.1.9"));
    }

    #[test]
    fn verifies_downloads() {
        let r = serde_json::json!({ "assets": [{ "name": "a.apk", "digest": "sha256:BA7816BF" }, { "name": "b.apk" }] });
        assert_eq!(asset_sha256(&r, "a.apk").as_deref(), Some("ba7816bf"));
        assert_eq!(asset_sha256(&r, "b.apk"), None);
        let f = std::env::temp_dir().join(format!("ttk-sha-{}", uuid::Uuid::new_v4()));
        std::fs::write(&f, b"abc").unwrap();
        assert_eq!(sha256(&f).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let _ = std::fs::remove_file(f);
    }

    #[test]
    fn picks_matching_asset() {
        let names = [
            "TontonanKu_0.2.0_aarch64.dmg",
            "TontonanKu_0.2.0_x64.dmg",
            "TontonanKu_0.2.0_x64-setup.exe",
        ];
        assert_eq!(pick_asset(&names, "macos", "aarch64"), Some("TontonanKu_0.2.0_aarch64.dmg"));
        assert_eq!(pick_asset(&names, "macos", "x86_64"), Some("TontonanKu_0.2.0_x64.dmg"));
        assert_eq!(pick_asset(&names, "windows", "x86_64"), Some("TontonanKu_0.2.0_x64-setup.exe"));
        assert_eq!(pick_asset(&names, "linux", "x86_64"), None);
        let names = ["TontonanKu_0.2.8_aarch64.dmg", "TontonanKu_0.2.8_android-arm64.apk"];
        assert_eq!(pick_asset(&names, "android", "aarch64"), Some("TontonanKu_0.2.8_android-arm64.apk"));
    }
}
