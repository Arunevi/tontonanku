//! Antrean unduhan. Menjalankan yt-dlp sebagai sidecar, membaca progress dari
//! stdout baris per baris, lalu meneruskannya ke UI lewat event Tauri.

pub mod subtitles;
pub mod ytdlp;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_shell::process::{CommandChild, CommandEvent};

use crate::error::{AppError, AppResult};
use crate::library;
use crate::state::AppState;
pub use ytdlp::Quality;

pub const EVENT_JOB: &str = "download://job";
pub const EVENT_REMOVED: &str = "download://removed";

/// Jumlah maksimum riwayat unduhan yang disimpan.
const HISTORY_KEEP: usize = 300;

/// Ruang kosong minimum sebelum unduhan dimulai.
const MIN_FREE_BYTES: u64 = 300 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running,
    Processing,
    Completed,
    Failed,
    Canceled,
    /// Dijeda karena tersambung ke Wi-Fi di luar pilihan; lanjut sendiri di Wi-Fi pilihan.
    Paused,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobError {
    pub kind: String,
    pub message: String,
}

impl From<&AppError> for JobError {
    fn from(e: &AppError) -> Self {
        JobError { kind: e.kind().into(), message: e.to_string() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadJob {
    pub id: String,
    pub url: String,
    pub video_id: String,
    pub title: String,
    pub quality: Quality,
    pub status: JobStatus,
    pub stage: String,
    /// 0–100
    pub progress: f64,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    /// byte per detik
    pub speed: Option<f64>,
    /// detik
    pub eta: Option<u64>,
    /// Bagian ke-n yang sedang diunduh (video lalu audio).
    pub part: u32,
    pub error: Option<JobError>,
    /// Masalah kecil yang tidak menggagalkan unduhan (mis. subtitle gagal).
    pub warning: Option<String>,
    /// Log yt-dlp (stderr terakhir) untuk disalin saat melaporkan error.
    pub log: Option<String>,
    pub created_at: i64,
    pub finished_at: Option<i64>,
    /// Dilanjutkan manual: boleh berjalan walau Wi-Fi bukan pilihan.
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueResult {
    pub added: Vec<DownloadJob>,
    pub skipped: Vec<String>,
    /// Ada unduhan baru yang langsung dijeda karena Wi-Fi bukan pilihan.
    pub paused: bool,
    pub network: crate::wifi::NetStatus,
}

#[derive(Default)]
struct Inner {
    jobs: Vec<DownloadJob>,
    children: HashMap<String, CommandChild>,
    cancel_requested: std::collections::HashSet<String>,
    /// Unduhan berjalan yang dihentikan karena Wi-Fi bukan pilihan.
    pause_requested: std::collections::HashSet<String>,
}

#[derive(Default)]
pub struct DownloadManager {
    inner: Mutex<Inner>,
}

impl DownloadManager {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn list(&self) -> Vec<DownloadJob> {
        self.lock().jobs.clone()
    }

    /// Memuat riwayat unduhan dari database saat aplikasi dimulai. Unduhan yang
    /// terputus karena aplikasi ditutup ditandai dibatalkan supaya bisa dicoba lagi.
    pub fn restore(&self, db: &crate::db::Db) {
        let rows = db.load_jobs(HISTORY_KEEP).unwrap_or_default();
        let mut jobs: Vec<DownloadJob> = rows.iter().filter_map(|r| serde_json::from_str(r).ok()).collect();
        for j in jobs.iter_mut() {
            if matches!(j.status, JobStatus::Queued | JobStatus::Running | JobStatus::Processing) {
                j.status = JobStatus::Canceled;
                j.stage = "Terhenti karena aplikasi ditutup".into();
                j.speed = None;
                j.eta = None;
                if let Ok(data) = serde_json::to_string(&*j) {
                    let _ = db.save_job(&j.id, &data, j.created_at);
                }
            }
        }
        self.lock().jobs = jobs;
    }

    fn update<F: FnOnce(&mut DownloadJob)>(&self, app: &AppHandle, id: &str, f: F) {
        let (snapshot, changed) = {
            let mut inner = self.lock();
            let Some(job) = inner.jobs.iter_mut().find(|j| j.id == id) else { return };
            let before = job.status;
            f(job);
            (job.clone(), before != job.status)
        };
        if changed {
            persist(app, &snapshot);
        }
        let _ = app.emit(EVENT_JOB, snapshot);
    }

    fn status_of(&self, id: &str) -> Option<JobStatus> {
        self.lock().jobs.iter().find(|j| j.id == id).map(|j| j.status)
    }
}

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

/// Menyimpan satu pekerjaan ke riwayat di database.
fn persist(app: &AppHandle, job: &DownloadJob) {
    if let Ok(data) = serde_json::to_string(job) {
        if let Err(e) = state(app).db.save_job(&job.id, &data, job.created_at) {
            log::warn!("gagal menyimpan riwayat unduhan: {e}");
        }
    }
}

/// Apakah kualitas ini sudah ada di pustaka untuk video tersebut.
fn have_quality(st: &AppState, video_id: &str, quality: Quality) -> bool {
    match quality {
        Quality::Best => st.db.video_exists(video_id).unwrap_or(false),
        q => st.db.get_file(video_id, &q.label()).ok().flatten().is_some(),
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectResult {
    pub entries: Vec<ytdlp::Entry>,
    pub playlist_title: Option<String>,
    /// ID video yang disebut langsung di URL (mis. `watch?v=…&list=…`).
    pub current_id: Option<String>,
    /// ID video yang sudah ada di galeri atau sedang di antrean.
    pub existing_ids: Vec<String>,
    /// Per ID video: label kualitas yang sudah diunduh ("720p", "audio", …).
    pub downloaded: HashMap<String, Vec<String>>,
    /// Per ID video: label kualitas yang sedang menunggu/diunduh.
    pub queued: HashMap<String, Vec<String>>,
}

/// Membaca isi URL (video tunggal atau playlist) tanpa mengunduh apa pun.
pub async fn inspect(app: &AppHandle, raw_url: &str) -> AppResult<InspectResult> {
    let url = ytdlp::validate_url(raw_url)?;
    let since = crate::tools::ytdlp_generation();
    let read = || async { Ok::<_, AppError>(ytdlp::command(app)?.args(ytdlp::expand_args(&url)).output().await?) };
    let mut output = read().await?;
    if output.stdout.is_empty()
        && ytdlp::looks_outdated(&String::from_utf8_lossy(&output.stderr))
        && crate::tools::refresh_ytdlp(app, since).await
    {
        output = read().await?;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut entries: Vec<_> = stdout.lines().filter_map(ytdlp::parse_entry).collect();
    if entries.is_empty() {
        let stderr: Vec<String> = String::from_utf8_lossy(&output.stderr).lines().map(String::from).collect();
        return Err(if stderr.is_empty() {
            AppError::YtDlp("Tidak ada video yang ditemukan di alamat ini.".into())
        } else {
            ytdlp::classify_error(&stderr)
        });
    }
    // Playlist bisa memuat video yang sama dua kali.
    let mut seen = std::collections::HashSet::new();
    entries.retain(|e| seen.insert(e.id.clone()));

    let st = state(app);
    let mut downloaded: HashMap<String, Vec<String>> = HashMap::new();
    let mut queued: HashMap<String, Vec<String>> = HashMap::new();
    let existing_ids = {
        let inner = st.downloads.lock();
        let mut ids = Vec::new();
        for e in &entries {
            let active: Vec<String> = inner
                .jobs
                .iter()
                .filter(|j| j.video_id == e.id && !matches!(j.status, JobStatus::Failed | JobStatus::Canceled | JobStatus::Completed))
                .map(|j| j.quality.label())
                .collect();
            let files: Vec<String> = st
                .db
                .get_video(&e.id)
                .map(|v| v.files.into_iter().map(|f| f.label).collect())
                .unwrap_or_default();
            if !active.is_empty() || !files.is_empty() {
                ids.push(e.id.clone());
            }
            if !active.is_empty() {
                queued.insert(e.id.clone(), active);
            }
            if !files.is_empty() {
                downloaded.insert(e.id.clone(), files);
            }
        }
        ids
    };
    let playlist_title = if entries.len() > 1 {
        entries.iter().find_map(|e| e.playlist_title.clone())
    } else {
        None
    };
    let current_id = ytdlp::video_id_from_url(&url).filter(|id| entries.iter().any(|e| &e.id == id));
    Ok(InspectResult { entries, playlist_title, current_id, existing_ids, downloaded, queued })
}

/// Menambahkan video hasil `inspect` ke antrean, satu pekerjaan per kualitas.
/// Kualitas yang sudah ada di galeri atau sedang di antrean dilewati.
pub fn enqueue(app: &AppHandle, entries: Vec<ytdlp::Entry>, qualities: Vec<Quality>) -> AppResult<EnqueueResult> {
    for e in &entries {
        ytdlp::validate_url(&e.url)?;
    }
    let mut qualities = qualities;
    qualities.dedup();
    if qualities.is_empty() {
        qualities.push(Quality::Best);
    }
    let st = state(app);
    let mut added = Vec::new();
    let mut skipped = Vec::new();
    {
        let mut inner = st.downloads.lock();
        for e in entries {
          for &quality in &qualities {
            let in_queue = inner.jobs.iter().any(|j| {
                j.video_id == e.id
                    && j.quality == quality
                    && !matches!(j.status, JobStatus::Failed | JobStatus::Canceled | JobStatus::Completed)
            });
            if in_queue || have_quality(&st, &e.id, quality) {
                skipped.push(if qualities.len() > 1 { format!("{} ({})", e.title, quality.label()) } else { e.title.clone() });
                continue;
            }
            let job = DownloadJob {
                id: uuid::Uuid::new_v4().to_string(),
                url: e.url.clone(),
                video_id: e.id.clone(),
                title: e.title.clone(),
                quality,
                status: JobStatus::Queued,
                stage: "Menunggu giliran".into(),
                progress: 0.0,
                downloaded_bytes: 0,
                total_bytes: None,
                speed: None,
                eta: None,
                part: 0,
                error: None,
                warning: None,
                log: None,
                created_at: crate::db::now_ms(),
                finished_at: None,
                force: false,
            };
            inner.jobs.push(job.clone());
            added.push(job);
          }
        }
    }
    for job in &added {
        persist(app, job);
        let _ = app.emit(EVENT_JOB, job);
    }
    pump(app);
    let ids: Vec<&str> = added.iter().map(|j| j.id.as_str()).collect();
    let paused = st.downloads.list().iter().any(|j| ids.contains(&j.id.as_str()) && j.status == JobStatus::Paused);
    Ok(EnqueueResult { added, skipped, paused, network: crate::wifi::status() })
}

fn network_stage() -> String {
    match crate::wifi::status().ssid {
        Some(s) => format!("Dijeda: Wi-Fi \"{s}\" bukan pilihan"),
        None => "Dijeda: Wi-Fi bukan pilihan".into(),
    }
}

/// Menjeda semua unduhan (kecuali yang dilanjutkan manual) karena Wi-Fi bukan pilihan.
/// Unduhan yang sedang diproses (digabung/diubah) dibiarkan selesai.
pub fn pause_for_network(app: &AppHandle) {
    let st = state(app);
    let stage = network_stage();
    let (changed, children) = {
        let mut inner = st.downloads.lock();
        let mut changed = Vec::new();
        let mut kill = Vec::new();
        let running: Vec<String> = inner
            .jobs
            .iter()
            .filter(|j| !j.force && j.status == JobStatus::Running)
            .map(|j| j.id.clone())
            .collect();
        for id in &running {
            inner.pause_requested.insert(id.clone());
            if let Some(c) = inner.children.remove(id) {
                kill.push(c);
            }
        }
        for j in inner.jobs.iter_mut().filter(|j| !j.force && matches!(j.status, JobStatus::Queued | JobStatus::Running)) {
            j.status = JobStatus::Paused;
            j.stage = stage.clone();
            j.speed = None;
            j.eta = None;
            changed.push(j.clone());
        }
        (changed, kill)
    };
    // yt-dlp dihentikan; bagian yang sudah terunduh dilanjutkan nanti (--continue).
    for c in children {
        let _ = c.kill();
    }
    for job in &changed {
        persist(app, job);
        let _ = app.emit(EVENT_JOB, job);
    }
}

/// Melanjutkan unduhan yang dijeda (dipanggil saat tersambung ke Wi-Fi pilihan).
pub fn resume_for_network(app: &AppHandle) {
    let st = state(app);
    let changed: Vec<DownloadJob> = {
        let mut inner = st.downloads.lock();
        let busy: std::collections::HashSet<String> = inner.pause_requested.iter().cloned().collect();
        inner
            .jobs
            .iter_mut()
            .filter(|j| j.status == JobStatus::Paused && !busy.contains(&j.id))
            .map(|j| {
                j.status = JobStatus::Queued;
                j.stage = "Menunggu giliran".into();
                j.clone()
            })
            .collect()
    };
    if changed.is_empty() {
        return;
    }
    for job in &changed {
        persist(app, job);
        let _ = app.emit(EVENT_JOB, job);
    }
    pump(app);
}

/// Melanjutkan unduhan yang dijeda secara manual, walau Wi-Fi bukan pilihan.
/// `ids` kosong = semua yang dijeda.
pub fn resume(app: &AppHandle, ids: &[String]) -> usize {
    let st = state(app);
    let changed: Vec<DownloadJob> = {
        let mut inner = st.downloads.lock();
        let busy: std::collections::HashSet<String> = inner.pause_requested.iter().cloned().collect();
        inner
            .jobs
            .iter_mut()
            .filter(|j| j.status == JobStatus::Paused && (ids.is_empty() || ids.contains(&j.id)))
            .map(|j| {
                j.force = true;
                // Yang masih dihentikan dilanjutkan oleh finish_job setelah prosesnya selesai.
                if !busy.contains(&j.id) {
                    j.status = JobStatus::Queued;
                    j.stage = "Menunggu giliran".into();
                }
                j.clone()
            })
            .collect()
    };
    for job in &changed {
        persist(app, job);
        let _ = app.emit(EVENT_JOB, job);
    }
    pump(app);
    changed.len()
}

/// Memulai pekerjaan yang menunggu selama slot paralel masih tersedia.
pub fn pump(app: &AppHandle) {
    let st = state(app);
    let max = st.settings().max_parallel.max(1) as usize;
    let allowed = crate::wifi::downloads_allowed();
    let stage = network_stage();
    let mut paused: Vec<DownloadJob> = Vec::new();
    let to_start: Vec<String> = {
        let mut inner = st.downloads.lock();
        // Wi-Fi bukan pilihan: yang menunggu dijeda, kecuali yang dilanjutkan manual.
        if !allowed {
            for j in inner.jobs.iter_mut().filter(|j| j.status == JobStatus::Queued && !j.force) {
                j.status = JobStatus::Paused;
                j.stage = stage.clone();
                paused.push(j.clone());
            }
        }
        let running = inner
            .jobs
            .iter()
            .filter(|j| matches!(j.status, JobStatus::Running | JobStatus::Processing))
            .count();
        let free = max.saturating_sub(running);
        // Dua kualitas dari video yang sama dijalankan bergiliran, supaya yang
        // kedua tahu videonya sudah ada dan tidak menimpa berkas pertama.
        let mut busy_videos: std::collections::HashSet<String> = inner
            .jobs
            .iter()
            .filter(|j| matches!(j.status, JobStatus::Running | JobStatus::Processing))
            .map(|j| j.video_id.clone())
            .collect();
        let mut ids: Vec<String> = Vec::new();
        for j in inner.jobs.iter().filter(|j| j.status == JobStatus::Queued) {
            if ids.len() >= free {
                break;
            }
            if busy_videos.insert(j.video_id.clone()) {
                ids.push(j.id.clone());
            }
        }
        for job in inner.jobs.iter_mut().filter(|j| ids.contains(&j.id)) {
            job.status = JobStatus::Running;
            job.stage = "Memulai".into();
        }
        ids
    };
    for job in &paused {
        persist(app, job);
        let _ = app.emit(EVENT_JOB, job);
    }
    for id in to_start {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let result = run_with_refresh(&app, &id).await;
            finish_job(&app, &id, result);
            pump(&app);
        });
    }
}

/// Menjalankan unduhan; bila YouTube menolaknya karena yt-dlp sudah ketinggalan
/// (mis. HTTP 403), yt-dlp diperbarui lalu unduhan diulang sekali.
async fn run_with_refresh(app: &AppHandle, id: &str) -> AppResult<PathBuf> {
    let since = crate::tools::ytdlp_generation();
    let first = run_job(app, id).await;
    let st = state(app);
    let (stopped, outdated) = {
        let inner = st.downloads.lock();
        let job = inner.jobs.iter().find(|j| j.id == id);
        (
            job.map(|j| j.status == JobStatus::Canceled).unwrap_or(true) || inner.pause_requested.contains(id),
            job.and_then(|j| j.log.as_deref()).map(ytdlp::looks_outdated).unwrap_or(false),
        )
    };
    if first.is_ok() || stopped || !outdated {
        return first;
    }
    st.downloads.update(app, id, |j| {
        j.stage = "Memperbarui yt-dlp".into();
        j.speed = None;
        j.eta = None;
    });
    if !crate::tools::refresh_ytdlp(app, since).await {
        return first;
    }
    // Dibatalkan atau dijeda selama yt-dlp diperbarui.
    let go = {
        let inner = st.downloads.lock();
        let running = inner.jobs.iter().any(|j| j.id == id && matches!(j.status, JobStatus::Running | JobStatus::Processing));
        running && !inner.pause_requested.contains(id)
    };
    if !go {
        return first;
    }
    st.downloads.update(app, id, |j| {
        j.status = JobStatus::Running;
        j.progress = 0.0;
        j.downloaded_bytes = 0;
        j.part = 0;
        j.log = None;
    });
    run_job(app, id).await
}

async fn run_job(app: &AppHandle, id: &str) -> AppResult<PathBuf> {
    let st = state(app);
    let job = st
        .downloads
        .list()
        .into_iter()
        .find(|j| j.id == id)
        .ok_or_else(|| AppError::NotFound("pekerjaan unduhan".into()))?;
    st.downloads.update(app, id, |j| {
        j.stage = "Mengambil info video".into();
    });

    let dir = PathBuf::from(&st.settings().download_dir);
    std::fs::create_dir_all(&dir)?;
    if let Ok(free) = fs4::available_space(&dir) {
        if free < MIN_FREE_BYTES {
            return Err(AppError::DiskFull(format!(
                "Sisa ruang hanya {} MB di folder unduhan.",
                free / 1024 / 1024
            )));
        }
    }

    // Video sudah ada di pustaka: yang diunduh adalah resolusi tambahan.
    let extra = st.db.video_exists(&job.video_id).unwrap_or(false);
    let (mut rx, child) = ytdlp::command(app)?
        .args(ytdlp::download_args(&job.url, &dir, job.quality, extra))
        .spawn()?;
    {
        let mut inner = st.downloads.lock();
        if inner.pause_requested.contains(id) {
            // Dijeda tepat saat dimulai.
            let _ = child.kill();
        } else {
            inner.children.insert(id.to_string(), child);
        }
    }

    let mut stderr_tail: Vec<String> = Vec::new();
    let mut final_path: Option<PathBuf> = None;
    let mut meta = ytdlp::FileMeta::default();
    let mut exit_code: Option<i32> = None;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_downloaded: u64 = 0;
    let mut stdout_buf = String::new();
    let mut stderr_buf = String::new();

    while let Some(event) = rx.recv().await {
        match event {
            CommandEvent::Stdout(bytes) => {
                stdout_buf.push_str(&String::from_utf8_lossy(&bytes));
                while let Some(pos) = stdout_buf.find(['\n', '\r']) {
                    let line: String = stdout_buf.drain(..=pos).collect();
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    if let Some(p) = ytdlp::parse_progress(line) {
                        let new_part = p.downloaded.unwrap_or(0) < last_downloaded;
                        last_downloaded = p.downloaded.unwrap_or(0);
                        // Batasi frekuensi event ke UI (~5x per detik).
                        if last_emit.elapsed() < Duration::from_millis(200) && !p.finished && !new_part {
                            continue;
                        }
                        last_emit = Instant::now();
                        st.downloads.update(app, id, |j| {
                            if new_part || j.part == 0 {
                                j.part += 1;
                            }
                            j.status = JobStatus::Running;
                            j.stage = if j.quality.is_audio() {
                                "Mengunduh audio".into()
                            } else if j.part > 1 {
                                format!("Mengunduh bagian {}", j.part)
                            } else {
                                "Mengunduh".into()
                            };
                            j.downloaded_bytes = p.downloaded.unwrap_or(j.downloaded_bytes);
                            j.total_bytes = p.total.or(j.total_bytes);
                            j.speed = p.speed;
                            j.eta = p.eta;
                            if let Some(total) = j.total_bytes.filter(|t| *t > 0) {
                                j.progress = (j.downloaded_bytes as f64 / total as f64 * 100.0).min(100.0);
                            }
                        });
                    } else if let Some(stage) = ytdlp::parse_postprocess(line) {
                        st.downloads.update(app, id, |j| {
                            j.status = JobStatus::Processing;
                            j.stage = stage;
                            j.progress = 100.0;
                            j.speed = None;
                            j.eta = None;
                        });
                    } else if let Some(m) = ytdlp::parse_meta(line) {
                        meta = m;
                    } else if let Some(path) = ytdlp::parse_done(line) {
                        final_path = Some(path);
                    }
                }
            }
            CommandEvent::Stderr(bytes) => {
                stderr_buf.push_str(&String::from_utf8_lossy(&bytes));
                while let Some(pos) = stderr_buf.find('\n') {
                    let line: String = stderr_buf.drain(..=pos).collect();
                    let line = line.trim().to_string();
                    if !line.is_empty() {
                        log::debug!("yt-dlp[{id}]: {line}");
                        stderr_tail.push(line);
                        if stderr_tail.len() > 40 {
                            stderr_tail.remove(0);
                        }
                    }
                }
            }
            CommandEvent::Error(err) => stderr_tail.push(err),
            CommandEvent::Terminated(payload) => {
                exit_code = payload.code;
                break;
            }
            _ => {}
        }
    }
    if !stdout_buf.trim().is_empty() {
        if let Some(path) = ytdlp::parse_done(stdout_buf.trim()) {
            final_path = Some(path);
        }
    }
    if !stderr_buf.trim().is_empty() {
        stderr_tail.push(stderr_buf.trim().to_string());
    }

    let was_canceled = {
        let mut inner = st.downloads.lock();
        inner.children.remove(id);
        inner.cancel_requested.remove(id)
    };
    if was_canceled {
        return Err(AppError::Other("Dibatalkan".into()));
    }
    if st.downloads.lock().pause_requested.contains(id) && final_path.as_ref().map(|p| !p.exists()).unwrap_or(true) {
        return Err(AppError::Other("Dijeda".into()));
    }

    // Berhasil jika berkas akhir ada, walau yt-dlp keluar dengan kode != 0
    // karena error kecil (dengan --ignore-errors, mis. subtitle kena HTTP 429).
    match final_path {
        Some(path) if path.exists() => {
            let mut warning = ytdlp::nonfatal_warning(&stderr_tail);
            // Situs selain YouTube kadang memberi MKV/FLV/TS yang tidak bisa diputar
            // WebView: ubah ke MP4 dulu (berkas asli dihapus bila berhasil).
            let path = if crate::media::needs_conversion(&path) {
                make_playable(app, id, &path, &mut meta, &mut warning).await
            } else {
                path
            };
            let video_id = if extra {
                add_rendition(&st, &job, &path, &meta, &mut warning)?
            } else {
                let mut video = ytdlp::build_video(&path, &job.url, job.quality.is_audio(), &meta)?;
                // Situs tanpa thumbnail (atau thumbnail gagal diunduh): ambil dari bingkai video.
                if video.thumbnail_path.is_none() {
                    st.downloads.update(app, id, |j| {
                        j.status = JobStatus::Processing;
                        j.stage = "Membuat thumbnail".into();
                    });
                    let out = path.with_extension("jpg");
                    if crate::media::make_thumbnail(app, &path, &out, video.duration, video.audio_only).await {
                        video.thumbnail_path = Some(out.to_string_lossy().into_owned());
                    }
                }
                st.db.upsert_video(&video)?;
                video.id
            };
            library::allow_path(app, &path);
            let _ = app.emit(library::EVENT_LIBRARY_CHANGED, &video_id);
            crate::marks::prefetch(app, &video_id);
            // Subtitle gagal (mis. HTTP 429): masukkan antrean untuk dicoba lagi nanti.
            if !extra && !job.quality.is_audio() && ytdlp::subtitles_failed(&stderr_tail) {
                subtitles::queue_retry(app, &video_id, subtitles::DEFAULT_LANGS, warning.as_deref());
                warning = Some(format!(
                    "{} Subtitle masuk antrean dan akan dicoba lagi otomatis, atau unduh dari pemutar.",
                    warning.unwrap_or_default()
                ).trim().to_string());
            }
            let log = (exit_code != Some(0)).then(|| stderr_tail.join("\n"));
            st.downloads.update(app, id, |j| {
                j.warning = warning;
                j.log = log;
            });
            Ok(path)
        }
        _ => {
            let log = stderr_tail.join("\n");
            st.downloads.update(app, id, |j| j.log = Some(log));
            Err(if exit_code == Some(0) {
                AppError::YtDlp("Unduhan selesai tetapi berkas akhirnya tidak ditemukan.".into())
            } else {
                ytdlp::classify_error(&stderr_tail)
            })
        }
    }
}

/// Mengubah berkas hasil unduhan ke MP4/M4A agar bisa diputar. Bila gagal, berkas
/// asli dipakai apa adanya dan pengguna diberi tahu.
async fn make_playable(
    app: &AppHandle,
    id: &str,
    path: &std::path::Path,
    meta: &mut ytdlp::FileMeta,
    warning: &mut Option<String>,
) -> PathBuf {
    let st = state(app);
    let dir = path.parent().map(PathBuf::from).unwrap_or_default();
    let base = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
    let progress = |pct: f64, encodes: bool| {
        st.downloads.update(app, id, |j| {
            j.status = JobStatus::Processing;
            j.progress = 100.0;
            j.speed = None;
            j.eta = None;
            j.stage = if encodes {
                format!("Mengubah {ext} ke MP4 ({pct:.0}%)")
            } else {
                format!("Membungkus ulang {ext} ke MP4 ({pct:.0}%)")
            };
        });
    };
    let audio_hint = meta.vcodec.as_deref().map(|v| v == "none").unwrap_or(false);
    let out = crate::media::converted_name(path, audio_hint);
    match crate::media::convert(app, path, &out, &dir, &base, &progress).await {
        Ok(c) => {
            // Nama hasil ditentukan sebelum isi berkas diketahui: samakan bila perlu.
            let out = if c.audio_only != audio_hint {
                let fixed = crate::media::converted_name(path, c.audio_only);
                if std::fs::rename(&c.file, &fixed).is_ok() { fixed } else { c.file.clone() }
            } else {
                c.file.clone()
            };
            let _ = std::fs::remove_file(path);
            meta.vcodec = c.vcodec.clone();
            meta.acodec = c.acodec.clone();
            out
        }
        Err(e) => {
            log::warn!("gagal mengubah {}: {e}", path.display());
            *warning = Some(format!("Berkas {ext} tidak bisa diubah ke MP4, jadi mungkin tidak bisa diputar di aplikasi."));
            path.to_path_buf()
        }
    }
}

/// Mencatat berkas resolusi tambahan untuk video yang sudah ada.
fn add_rendition(
    st: &AppState,
    job: &DownloadJob,
    path: &std::path::Path,
    meta: &ytdlp::FileMeta,
    warning: &mut Option<String>,
) -> AppResult<String> {
    let audio = job.quality.is_audio();
    let height = if audio { None } else { meta.height };
    let label = crate::db::VideoFile::label_for(height, audio);
    let new_path = path.to_string_lossy().into_owned();
    // Sumber tidak punya resolusi yang diminta dan yang didapat sudah ada: buang duplikatnya.
    if let Some(existing) = st.db.get_file(&job.video_id, &label)? {
        if existing.file_path != new_path && std::path::Path::new(&existing.file_path).exists() {
            let _ = std::fs::remove_file(path);
            *warning = Some(format!(
                "Sumber tidak menyediakan {} untuk video ini. Resolusi terdekat ({label}) sudah ada di galeri.",
                job.quality.label()
            ));
            return Ok(job.video_id.clone());
        }
    }
    let file = crate::db::VideoFile {
        label,
        width: if audio { None } else { meta.width },
        height,
        file_path: new_path,
        filesize: std::fs::metadata(path).map(|m| m.len() as i64).unwrap_or(0),
        vcodec: meta.vcodec.clone(),
        acodec: meta.acodec.clone(),
        fps: meta.fps,
        created_at: crate::db::now_ms(),
    };
    st.db.add_file(&job.video_id, &file)?;
    Ok(job.video_id.clone())
}

fn finish_job(app: &AppHandle, id: &str, result: AppResult<PathBuf>) {
    let st = state(app);
    let canceled = st.downloads.status_of(id) == Some(JobStatus::Canceled);
    let pause_asked = st.downloads.lock().pause_requested.remove(id);
    if pause_asked && result.is_err() && !canceled {
        let stage = network_stage();
        st.downloads.update(app, id, |j| {
            // Sudah dilanjutkan manual selama yt-dlp dihentikan: antre lagi.
            if j.force {
                j.status = JobStatus::Queued;
                j.stage = "Menunggu giliran".into();
            } else {
                j.status = JobStatus::Paused;
                j.stage = stage;
            }
            j.speed = None;
            j.eta = None;
        });
        // Wi-Fi bisa saja sudah kembali ke pilihan selama yt-dlp dihentikan.
        if crate::wifi::downloads_allowed() {
            resume_for_network(app);
        }
        return;
    }
    st.downloads.update(app, id, |j| {
        j.finished_at = Some(crate::db::now_ms());
        j.speed = None;
        j.eta = None;
        match &result {
            _ if canceled => {
                j.status = JobStatus::Canceled;
                j.stage = "Dibatalkan".into();
            }
            Ok(_) => {
                j.status = JobStatus::Completed;
                j.stage = "Selesai".into();
                j.progress = 100.0;
                j.error = None;
            }
            Err(e) => {
                j.status = JobStatus::Failed;
                j.stage = "Gagal".into();
                j.error = Some(JobError::from(e));
            }
        }
    });
    if let Some(job) = st.downloads.list().into_iter().find(|j| j.id == id) {
        persist(app, &job);
    }
}

pub fn cancel(app: &AppHandle, id: &str) -> AppResult<()> {
    let st = state(app);
    let child = {
        let mut inner = st.downloads.lock();
        let job = inner
            .jobs
            .iter_mut()
            .find(|j| j.id == id)
            .ok_or_else(|| AppError::NotFound("pekerjaan unduhan".into()))?;
        if matches!(job.status, JobStatus::Completed | JobStatus::Failed | JobStatus::Canceled) {
            return Ok(());
        }
        job.status = JobStatus::Canceled;
        job.stage = "Dibatalkan".into();
        job.speed = None;
        job.eta = None;
        let child = inner.children.remove(id);
        if child.is_some() {
            inner.cancel_requested.insert(id.to_string());
        }
        child
    };
    if let Some(child) = child {
        let _ = child.kill();
    }
    if let Some(job) = st.downloads.list().into_iter().find(|j| j.id == id) {
        persist(app, &job);
        let _ = app.emit(EVENT_JOB, job);
    }
    pump(app);
    Ok(())
}

/// Membatalkan semua unduhan yang sedang berjalan atau menunggu.
pub fn cancel_all(app: &AppHandle) -> AppResult<usize> {
    let ids: Vec<String> = state(app)
        .downloads
        .list()
        .into_iter()
        .filter(|j| matches!(j.status, JobStatus::Queued | JobStatus::Paused | JobStatus::Running | JobStatus::Processing))
        .map(|j| j.id)
        .collect();
    // Batalkan yang menunggu dulu supaya slot yang terbebas tidak langsung terisi.
    let st = state(app);
    {
        let mut inner = st.downloads.lock();
        for j in inner.jobs.iter_mut().filter(|j| matches!(j.status, JobStatus::Queued | JobStatus::Paused)) {
            j.status = JobStatus::Canceled;
            j.stage = "Dibatalkan".into();
        }
    }
    for id in &ids {
        cancel(app, id)?;
    }
    for job in st.downloads.list().into_iter().filter(|j| ids.contains(&j.id)) {
        persist(app, &job);
        let _ = app.emit(EVENT_JOB, job);
    }
    Ok(ids.len())
}

pub fn retry(app: &AppHandle, id: &str) -> AppResult<()> {
    let st = state(app);
    st.downloads.update(app, id, |j| {
        if matches!(j.status, JobStatus::Failed | JobStatus::Canceled) {
            j.status = JobStatus::Queued;
            j.stage = "Menunggu giliran".into();
            j.error = None;
            j.progress = 0.0;
            j.downloaded_bytes = 0;
            j.part = 0;
            j.warning = None;
            j.log = None;
            j.finished_at = None;
        }
    });
    pump(app);
    Ok(())
}

/// Menghapus pekerjaan yang sudah selesai/batal/gagal dari daftar antrean.
pub fn clear_finished(app: &AppHandle) {
    let st = state(app);
    let removed: Vec<String> = {
        let mut inner = st.downloads.lock();
        let (done, keep): (Vec<_>, Vec<_>) = inner.jobs.drain(..).partition(|j| {
            matches!(j.status, JobStatus::Completed | JobStatus::Canceled | JobStatus::Failed)
        });
        inner.jobs = keep;
        done.into_iter().map(|j| j.id).collect()
    };
    let _ = st.db.delete_jobs(&removed);
    let _ = app.emit(EVENT_REMOVED, removed);
}

/// Mematikan semua proses yt-dlp yang masih berjalan (dipanggil saat keluar).
pub fn shutdown(app: &AppHandle) {
    let st = state(app);
    let children: Vec<CommandChild> = st.downloads.lock().children.drain().map(|(_, c)| c).collect();
    for child in children {
        let _ = child.kill();
    }
}
