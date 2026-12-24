//! Unduhan HTTP lewat `curl` bawaan sistem (macOS dan Windows 10+ sudah punya),
//! supaya aplikasi tidak perlu membawa pustaka HTTP sendiri.

use std::path::Path;
use std::time::Duration;

use crate::error::{AppError, AppResult};

pub const USER_AGENT: &str = "User-Agent: TontonanKu";

pub fn curl() -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

/// Pesan yang mudah dimengerti dari stderr curl.
pub fn friendly_error(stderr: &str) -> String {
    let lower = stderr.to_lowercase();
    if lower.contains("resolve") || lower.contains("connect") || lower.contains("network") || lower.contains("timed out") {
        "Tidak bisa terhubung ke internet. Periksa koneksi lalu coba lagi.".into()
    } else if lower.contains("404") {
        "Berkas tidak ditemukan di server (404).".into()
    } else if lower.contains("403") || lower.contains("429") {
        "Server menolak sementara (terlalu banyak permintaan). Coba lagi beberapa menit lagi.".into()
    } else {
        "Unduhan gagal. Coba lagi nanti.".into()
    }
}

/// Permintaan GET kecil. Mengembalikan kode status dan isinya.
pub fn get(url: &str) -> AppResult<(u16, String)> {
    let offline = || AppError::Other("Tidak bisa terhubung ke internet. Periksa koneksi lalu coba lagi.".into());
    #[cfg(target_os = "android")]
    let out = {
        // Android tidak punya `curl`; Python dari APK dipakai. Baris terakhir = kode status.
        const SCRIPT: &str = r#"
import sys, urllib.request, urllib.error
req = urllib.request.Request(sys.argv[1], headers={"User-Agent": "TontonanKu"})
try:
    with urllib.request.urlopen(req, timeout=20) as r:
        body, code = r.read(), r.status
except urllib.error.HTTPError as e:
    body, code = e.read(), e.code
sys.stdout.buffer.write(body + b"\n" + str(code).encode())
"#;
        use crate::tools::android;
        let python = android::python().filter(|_| android::ready()).ok_or_else(offline)?;
        std::process::Command::new(python).envs(android::env()).args(["-c", SCRIPT, url]).output()?
    };
    #[cfg(not(target_os = "android"))]
    let out = curl().args(["-sSL", "--max-time", "20", "-H", USER_AGENT, "-w", "\n%{http_code}", url]).output()?;
    if !out.status.success() {
        return Err(offline());
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let (body, code) = text.rsplit_once('\n').ok_or_else(offline)?;
    Ok((code.trim().parse().map_err(|_| offline())?, body.to_string()))
}

/// Ukuran berkas di `url` (mengikuti redirect), bila server memberitahukannya.
pub fn content_length(url: &str) -> Option<u64> {
    let out = curl()
        .args(["-sIL", "--max-time", "20", "-H", USER_AGENT, url])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case("content-length").then(|| v.trim().parse::<u64>().ok()).flatten()
        })
        .last()
        .filter(|n| *n > 0)
}

/// Mengunduh `url` ke `dest`, memanggil `progress(bytes_terunduh)` berkala.
pub async fn download(url: &str, dest: &Path, mut progress: impl FnMut(u64)) -> AppResult<u64> {
    let err_path = dest.with_extension("curl-err");
    let err_file = std::fs::File::create(&err_path)?;
    let mut child = curl()
        .args(["-fsSL", "--retry", "3", "--connect-timeout", "20", "-H", USER_AGENT, "-o"])
        .arg(dest)
        .arg(url)
        .stderr(err_file)
        .spawn()
        .map_err(|e| AppError::Other(format!("Tidak bisa menjalankan curl: {e}")))?;
    loop {
        if let Some(status) = child.try_wait()? {
            let stderr = std::fs::read_to_string(&err_path).unwrap_or_default();
            let _ = std::fs::remove_file(&err_path);
            if !status.success() {
                let _ = std::fs::remove_file(dest);
                return Err(AppError::Other(friendly_error(&stderr)));
            }
            break;
        }
        progress(std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0));
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let size = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
    progress(size);
    Ok(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_errors() {
        assert!(friendly_error("curl: (6) Could not resolve host: github.com").contains("internet"));
        assert!(friendly_error("curl: (22) The requested URL returned error: 404").contains("404"));
    }
}
