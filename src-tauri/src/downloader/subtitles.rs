//! Unduhan subtitle terpisah dari video: dipakai saat subtitle gagal ikut
//! terunduh (mis. YouTube membatasi permintaan) atau saat pengguna meminta
//! bahasa lain dari pemutar. Yang gagal masuk antrean dan dicoba lagi otomatis.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::ytdlp;
use crate::db::{now_ms, Subtitle};
use crate::error::{AppError, AppResult};
use crate::library;
use crate::state::AppState;

pub const EVENT_SUBTITLES: &str = "subtitles://changed";
/// Bahasa yang diunduh bersama video.
pub const DEFAULT_LANGS: &str = "id,en";
/// Setelah percobaan sebanyak ini, antrean berhenti mencoba otomatis.
const MAX_ATTEMPTS: i64 = 6;
/// Jeda pemeriksaan antrean di latar belakang.
const TICK: Duration = Duration::from_secs(5 * 60);

static RUNNING: AtomicBool = AtomicBool::new(false);

/// Jeda sebelum percobaan berikutnya: 10 mnt, 30 mnt, 1 j, 3 j, 6 j, …
fn backoff_ms(attempts: i64) -> i64 {
    let mins = match attempts {
        0 | 1 => 10,
        2 => 30,
        3 => 60,
        4 => 180,
        _ => 360,
    };
    mins * 60 * 1000
}

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

fn notify(app: &AppHandle, video_id: &str) {
    let _ = app.emit(EVENT_SUBTITLES, video_id);
}

/// Hasil gagal: `retry` berarti layak dicoba lagi nanti (jaringan, HTTP 429).
pub struct FetchError {
    pub error: AppError,
    pub retry: bool,
}

/// Mengunduh subtitle untuk satu video lalu memperbarui pustaka.
pub async fn fetch(app: &AppHandle, video_id: &str, langs: &str) -> Result<Vec<Subtitle>, FetchError> {
    let fail = |error: AppError, retry: bool| FetchError { error, retry };
    let st = state(app);
    let video = st.db.get_video(video_id).map_err(|e| fail(e, false))?;
    let file = Path::new(&video.file_path);
    if !file.exists() {
        return Err(fail(AppError::NotFound("berkas video di disk".into()), false));
    }
    let before = video.subtitles.len();
    let output = ytdlp::command(app)
        .map_err(|e| fail(e, false))?
        .args(ytdlp::subtitle_args(&video.source_url, file, langs))
        .output()
        .await
        .map_err(|e| fail(AppError::Other(e.to_string()), true))?;
    let stderr: Vec<String> = String::from_utf8_lossy(&output.stderr).lines().map(String::from).collect();

    let subs = ytdlp::scan_subtitles(file);
    for s in &subs {
        ytdlp::clean_vtt_file(Path::new(&s.path));
    }
    let wanted: Vec<&str> = langs.split(',').map(str::trim).filter(|l| !l.is_empty()).collect();
    let got_wanted = subs.iter().any(|s| wanted.iter().any(|w| s.lang == *w || s.lang.starts_with(&format!("{w}-"))));
    if subs.len() != before || got_wanted {
        st.db.set_subtitles(video_id, &subs).map_err(|e| fail(e, false))?;
        library::allow_path(app, file);
        let _ = app.emit(library::EVENT_LIBRARY_CHANGED, video_id);
    }
    if got_wanted {
        return Ok(subs);
    }
    if ytdlp::subtitles_failed(&stderr) || !output.status.success() {
        let err = match ytdlp::classify_error(&stderr) {
            AppError::YtDlp(m) if m.starts_with("yt-dlp gagal") => {
                AppError::YtDlp("Subtitle gagal diunduh. Coba lagi nanti.".into())
            }
            other => other,
        };
        let retry = !matches!(err, AppError::InvalidUrl(_));
        return Err(fail(err, retry));
    }
    Err(fail(
        AppError::NotFound("subtitle untuk bahasa ini (video tidak menyediakannya)".into()),
        false,
    ))
}

/// Mencatat subtitle yang gagal supaya dicoba lagi nanti.
pub fn queue_retry(app: &AppHandle, video_id: &str, langs: &str, error: Option<&str>) {
    let next = now_ms() + backoff_ms(0);
    if let Err(e) = state(app).db.queue_subtitles(video_id, langs, error, next) {
        log::warn!("gagal mencatat antrean subtitle: {e}");
    }
    notify(app, video_id);
}

/// Mengunduh subtitle sekarang (dari tombol di pemutar). Bila gagal karena
/// jaringan/pembatasan, permintaan dimasukkan antrean.
pub async fn download_now(app: &AppHandle, video_id: &str, langs: &str) -> AppResult<Vec<Subtitle>> {
    match fetch(app, video_id, langs).await {
        Ok(subs) => {
            let _ = state(app).db.remove_subtitle_job(video_id, langs);
            notify(app, video_id);
            Ok(subs)
        }
        Err(FetchError { error, retry: true }) => {
            queue_retry(app, video_id, langs, Some(&error.to_string()));
            Err(AppError::YtDlp(format!(
                "{error} Permintaan ini masuk antrean subtitle dan akan dicoba lagi otomatis."
            )))
        }
        Err(FetchError { error, .. }) => Err(error),
    }
}

/// Menjalankan antrean subtitle yang sudah waktunya dicoba (satu per satu).
pub async fn run_pending(app: &AppHandle) {
    // Tunggu sampai alat pengunduh terpasang (diunduh saat pertama dibuka).
    if crate::tools::path(crate::tools::Tool::YtDlp).is_none() {
        return;
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let st = state(app);
    let jobs = st.db.list_subtitle_jobs().unwrap_or_default();
    let now = now_ms();
    for job in jobs.into_iter().filter(|j| j.status != "running" && j.next_attempt_at <= now && j.attempts < MAX_ATTEMPTS) {
        let _ = st.db.update_subtitle_job(&job.video_id, &job.langs, "running", None, job.next_attempt_at, false);
        notify(app, &job.video_id);
        match fetch(app, &job.video_id, &job.langs).await {
            Ok(_) => {
                let _ = st.db.remove_subtitle_job(&job.video_id, &job.langs);
            }
            Err(FetchError { error, retry }) => {
                let attempts = job.attempts + 1;
                let next = if retry && attempts < MAX_ATTEMPTS { now_ms() + backoff_ms(attempts) } else { i64::MAX };
                let _ = st.db.update_subtitle_job(&job.video_id, &job.langs, "failed", Some(&error.to_string()), next, true);
            }
        }
        notify(app, &job.video_id);
        // Beri jeda antar video supaya tidak memicu pembatasan lagi.
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    RUNNING.store(false, Ordering::SeqCst);
}

/// Memaksa satu entri antrean dicoba sekarang.
pub async fn retry_now(app: &AppHandle, video_id: &str, langs: &str) -> AppResult<()> {
    state(app).db.update_subtitle_job(video_id, langs, "pending", None, 0, false)?;
    notify(app, video_id);
    run_pending(app).await;
    Ok(())
}

/// Pemeriksa antrean di latar belakang, berjalan selama aplikasi hidup.
pub fn start_worker(app: &AppHandle) {
    let _ = state(app).db.reset_running_subtitle_jobs();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Beri waktu aplikasi selesai dimuat dulu.
        tokio::time::sleep(Duration::from_secs(20)).await;
        loop {
            // Coba ulang otomatis hanya di Wi-Fi pilihan (tombol manual tetap jalan).
            if crate::wifi::downloads_allowed() {
                run_pending(&app).await;
            }
            tokio::time::sleep(TICK).await;
        }
    });
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleOption {
    pub lang: String,
    pub name: String,
    /// `true` bila subtitle dibuat otomatis (atau diterjemahkan otomatis) oleh YouTube.
    pub auto: bool,
}

/// Bahasa terjemahan otomatis yang ditawarkan selain bahasa asli.
const PREFERRED_AUTO: &[&str] = &[
    "id", "en", "ms", "ja", "ko", "zh-Hans", "zh-Hant", "ar", "hi", "th", "vi", "es", "pt", "fr", "de", "ru", "tr", "it", "nl",
];

/// Daftar bahasa subtitle yang bisa diunduh, dibaca dari `.info.json`.
pub fn options_from_info(info: &serde_json::Value) -> Vec<SubtitleOption> {
    let name_of = |v: &serde_json::Value, lang: &str| {
        v.as_array()
            .and_then(|a| a.iter().find_map(|f| f.get("name").and_then(|n| n.as_str())))
            .map(str::to_string)
            .unwrap_or_else(|| lang.to_string())
    };
    let mut out: Vec<SubtitleOption> = Vec::new();
    if let Some(map) = info.get("subtitles").and_then(|s| s.as_object()) {
        for (lang, v) in map {
            if lang == "live_chat" {
                continue;
            }
            out.push(SubtitleOption { lang: lang.clone(), name: name_of(v, lang), auto: false });
        }
    }
    if let Some(map) = info.get("automatic_captions").and_then(|s| s.as_object()) {
        for (lang, v) in map {
            let keep = lang.ends_with("-orig") || PREFERRED_AUTO.contains(&lang.as_str());
            if keep && !out.iter().any(|o| &o.lang == lang) {
                out.push(SubtitleOption { lang: lang.clone(), name: name_of(v, lang), auto: true });
            }
        }
    }
    out.sort_by(|a, b| a.auto.cmp(&b.auto).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_subtitle_options() {
        let info = serde_json::json!({
            "subtitles": { "en": [{ "ext": "vtt", "name": "English" }], "live_chat": [] },
            "automatic_captions": {
                "en": [{ "name": "English" }],
                "id": [{ "name": "Indonesian" }],
                "en-orig": [{ "name": "English (Original)" }],
                "sw": [{ "name": "Swahili" }]
            }
        });
        let opts = options_from_info(&info);
        let langs: Vec<_> = opts.iter().map(|o| (o.lang.as_str(), o.auto)).collect();
        assert_eq!(langs, vec![("en", false), ("en-orig", true), ("id", true)]);
        assert!(options_from_info(&serde_json::Value::Null).is_empty());
    }

    #[test]
    fn backoff_grows() {
        assert!(backoff_ms(1) < backoff_ms(2));
        assert_eq!(backoff_ms(9), backoff_ms(5));
    }
}
