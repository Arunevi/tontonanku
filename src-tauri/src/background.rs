//! Android: unduhan dan kiriman tetap berjalan saat layar mati atau aplikasi di latar.
//!
//! Selama ada pekerjaan, `DownloadService` (foreground service) menahan proses tetap hidup
//! dan menampilkan progresnya di notifikasi. Di sistem lain modul ini tidak berbuat apa-apa.

#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::downloader::{DownloadJob, JobStatus};
use crate::state::AppState;

/// Kiriman dari perangkat lain yang sedang diterima: id → (judul, persen).
static TRANSFERS: Mutex<BTreeMap<String, (String, f64)>> = Mutex::new(BTreeMap::new());

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub active: bool,
    pub title: String,
    pub text: String,
    /// 0–100, atau `None` bila belum diketahui.
    pub progress: Option<u8>,
}

pub fn transfer(id: &str, title: &str, received: u64, total: u64, done: bool) {
    let mut t = TRANSFERS.lock().unwrap_or_else(|p| p.into_inner());
    if done {
        t.remove(id);
    } else {
        let pct = if total > 0 { received as f64 / total as f64 * 100.0 } else { 0.0 };
        t.insert(id.into(), (title.into(), pct));
    }
}

/// Isi notifikasi untuk keadaan sekarang.
pub fn notice(jobs: &[DownloadJob], transfers: &BTreeMap<String, (String, f64)>) -> Notice {
    let running: Vec<&DownloadJob> = jobs.iter().filter(|j| matches!(j.status, JobStatus::Running | JobStatus::Processing)).collect();
    let queued = jobs.iter().filter(|j| j.status == JobStatus::Queued).count();
    let count = running.len() + queued + transfers.len();
    if count == 0 {
        return Notice::default();
    }
    let title = match (running.len() + queued, transfers.len()) {
        (0, 1) => "Menerima kiriman".into(),
        (0, n) => format!("Menerima {n} kiriman"),
        (1, 0) => "Mengunduh video".into(),
        (n, 0) => format!("Mengunduh {n} video"),
        (n, m) => format!("Mengunduh {n} video, menerima {m} kiriman"),
    };
    let known: Vec<f64> = running
        .iter()
        .filter(|j| j.status == JobStatus::Processing || j.total_bytes.is_some())
        .map(|j| j.progress)
        .chain(transfers.values().map(|(_, p)| *p))
        .collect();
    // Angka satu pekerjaan yang jelas lebih berguna daripada rata-rata yang melompat-lompat.
    let progress = known.first().map(|p| p.clamp(0.0, 100.0) as u8);
    let text = match (running.first(), transfers.values().next()) {
        (Some(j), _) if progress.is_some() && j.total_bytes.is_some() => format!("{}% · {}", progress.unwrap_or(0), j.title),
        (Some(j), _) => format!("{} · {}", j.stage, j.title),
        (None, Some((title, p))) => format!("{p:.0}% · {title}"),
        (None, None) => "Menunggu giliran".into(),
    };
    Notice { active: true, title, text, progress }
}

pub fn start(app: &AppHandle) {
    if !cfg!(target_os = "android") {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut shown = Notice::default();
        loop {
            let next = {
                let jobs = app.state::<AppState>().downloads.list();
                let transfers = TRANSFERS.lock().unwrap_or_else(|p| p.into_inner()).clone();
                notice(&jobs, &transfers)
            };
            if next != shown {
                // Gagal (mis. dimulai saat aplikasi di latar): dicoba lagi di putaran berikutnya.
                match crate::android::download_notice(&app, &next).await {
                    Ok(()) => shown = next,
                    Err(e) => {
                        log::warn!("notifikasi unduhan gagal: {e}");
                        tokio::time::sleep(Duration::from_secs(10)).await;
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(status: &str, title: &str, progress: f64, total: Option<u64>) -> DownloadJob {
        serde_json::from_value(serde_json::json!({
            "id": title, "url": "", "videoId": title, "title": title, "quality": "best", "status": status, "stage": "Memulai",
            "progress": progress, "downloadedBytes": 0, "totalBytes": total, "speed": null, "eta": null, "part": 0,
            "error": null, "warning": null, "log": null, "createdAt": 0, "finishedAt": null,
        }))
        .unwrap()
    }

    #[test]
    fn describes_work() {
        let none = BTreeMap::new();
        assert_eq!(notice(&[], &none), Notice::default());
        // Selesai, gagal, dan dijeda tidak menahan aplikasi tetap hidup.
        assert!(!notice(&[job("completed", "a", 100.0, None), job("paused", "b", 3.0, None), job("failed", "c", 0.0, None)], &none).active);
        let n = notice(&[job("running", "Lagu", 42.7, Some(10)), job("queued", "b", 0.0, None)], &none);
        assert_eq!((n.title.as_str(), n.text.as_str(), n.progress), ("Mengunduh 2 video", "42% · Lagu", Some(42)));
        let n = notice(&[job("running", "Lagu", 0.0, None)], &none);
        assert_eq!((n.text.as_str(), n.progress), ("Memulai · Lagu", None));
        let t = BTreeMap::from([("x".to_string(), ("Film".to_string(), 12.4))]);
        let n = notice(&[], &t);
        assert_eq!((n.title.as_str(), n.text.as_str(), n.progress), ("Menerima kiriman", "12% · Film", Some(12)));
    }
}
