//! Langganan kanal dan playlist. Daftar video diperiksa berkala selama aplikasi
//! terbuka; video baru diunduh otomatis atau ditampilkan sebagai "baru".

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};

use crate::db::{Subscription, SubscriptionItem};
use crate::downloader::{self, ytdlp, Quality};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const EVENT_SUBSCRIPTIONS: &str = "subscriptions://changed";
/// Jeda pemeriksaan otomatis.
const INTERVAL: Duration = Duration::from_secs(3 * 60 * 60);
/// Kanal: hanya video terbaru yang dibaca setiap pemeriksaan (cepat).
const CHANNEL_LIMIT: u32 = 30;
/// Batas unduhan otomatis sekali periksa, supaya perubahan besar di playlist
/// tidak tiba-tiba mengunduh ratusan video.
const AUTO_LIMIT: usize = 10;

static CHECKING: AtomicBool = AtomicBool::new(false);

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

/// Merapikan alamat langganan. Kanal YouTube diarahkan ke tab "Video" supaya
/// yang dibaca adalah daftar video, bukan daftar tab.
pub fn normalize(url: &str) -> (String, &'static str) {
    let url = url.trim().trim_end_matches('/').to_string();
    let lower = url.to_lowercase();
    let host = lower.split("://").nth(1).and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or("");
    let is_youtube = host.ends_with("youtube.com");
    if lower.contains("list=") || lower.contains("/playlist") {
        return (url, "playlist");
    }
    if is_youtube {
        let path_start = url.find(host).map(|i| i + host.len()).unwrap_or(url.len());
        let (base, path) = url.split_at(path_start);
        let path = path.split(['?', '#']).next().unwrap_or("");
        let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let channel_len = match segs.first() {
            Some(s) if s.starts_with('@') => 1,
            Some(&"channel") | Some(&"c") | Some(&"user") if segs.len() >= 2 => 2,
            _ => 0,
        };
        if channel_len > 0 {
            return (format!("{base}/{}/videos", segs[..channel_len].join("/")), "channel");
        }
    }
    (url, "playlist")
}

fn clean_title(title: &str) -> String {
    let t = title.trim();
    for suffix in [" - Videos", " - Video", " - Shorts", " - Live"] {
        if let Some(s) = t.strip_suffix(suffix) {
            return s.trim().to_string();
        }
    }
    t.to_string()
}

/// Membaca daftar video sebuah langganan.
async fn list_entries(app: &AppHandle, url: &str, kind: &str) -> AppResult<(Vec<ytdlp::Entry>, Option<String>)> {
    let mut args = ytdlp::expand_args(url);
    if kind == "channel" {
        let at = args.len() - 1;
        args.insert(at, CHANNEL_LIMIT.to_string());
        args.insert(at, "--playlist-end".into());
    }
    let output = ytdlp::command(app)?.args(args).output().await?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut entries: Vec<ytdlp::Entry> = stdout.lines().filter_map(ytdlp::parse_entry).collect();
    if entries.is_empty() {
        let stderr: Vec<String> = String::from_utf8_lossy(&output.stderr).lines().map(String::from).collect();
        return Err(if stderr.is_empty() {
            AppError::YtDlp("Tidak ada video yang ditemukan di alamat ini.".into())
        } else {
            ytdlp::classify_error(&stderr)
        });
    }
    let mut seen = std::collections::HashSet::new();
    entries.retain(|e| seen.insert(e.id.clone()));
    let title = entries.iter().find_map(|e| e.playlist_title.clone()).map(|t| clean_title(&t));
    Ok((entries, title))
}

fn notify(app: &AppHandle) {
    let _ = app.emit(EVENT_SUBSCRIPTIONS, ());
}

/// Berlangganan. Video yang sudah ada saat ini dicatat sebagai "sudah terlihat",
/// kecuali `backfill` video terbaru yang langsung diunduh.
pub async fn add(app: &AppHandle, raw_url: &str, quality: &str, auto_download: bool, backfill: usize) -> AppResult<Subscription> {
    let url = ytdlp::validate_url(raw_url)?;
    let (url, kind) = normalize(&url);
    let st = state(app);
    if st.db.subscription_by_url(&url)?.is_some() {
        return Err(AppError::Other("Kamu sudah berlangganan alamat ini.".into()));
    }
    let (entries, title) = list_entries(app, &url, kind).await?;
    if entries.len() == 1 && title.is_none() {
        return Err(AppError::InvalidUrl(
            "Alamat ini satu video saja. Tempelkan alamat kanal atau playlist untuk berlangganan.".into(),
        ));
    }
    let quality = Quality::parse(quality).label();
    let title = title.unwrap_or_else(|| url.clone());
    let id = st.db.create_subscription(&url, &title, kind, &quality, auto_download)?;
    // Kanal: urutan terbaru dulu. Playlist: video terbaru biasanya di akhir.
    let newest: Vec<&ytdlp::Entry> = if kind == "channel" {
        entries.iter().take(backfill).collect()
    } else {
        entries.iter().rev().take(backfill).collect()
    };
    let newest_ids: Vec<String> = newest.iter().map(|e| e.id.clone()).collect();
    for e in &entries {
        let status = if newest_ids.contains(&e.id) { "queued" } else { "seen" };
        st.db.add_subscription_item(id, &e.id, &e.title, &e.url, e.duration, status)?;
    }
    if !newest.is_empty() {
        let list: Vec<ytdlp::Entry> = newest.into_iter().cloned().collect();
        downloader::enqueue(app, list, vec![Quality::parse(&quality)])?;
    }
    notify(app);
    st.db.get_subscription(id)
}

/// Memeriksa satu langganan. Mengembalikan jumlah video baru.
pub async fn check_one(app: &AppHandle, id: i64) -> AppResult<usize> {
    let st = state(app);
    let sub = st.db.get_subscription(id)?;
    let result = list_entries(app, &sub.url, &sub.kind).await;
    let (entries, _) = match result {
        Ok(r) => r,
        Err(e) => {
            st.db.mark_subscription_checked(id, Some(&e.to_string()))?;
            notify(app);
            return Err(e);
        }
    };
    let known = st.db.subscription_known_ids(id)?;
    let mut fresh: Vec<ytdlp::Entry> = entries.into_iter().filter(|e| !known.contains(&e.id)).collect();
    if sub.kind != "channel" {
        fresh.reverse(); // terbaru dulu
    }
    let mut to_download = Vec::new();
    for e in &fresh {
        let in_library = st.db.video_exists(&e.id).unwrap_or(false);
        let auto = sub.auto_download && !in_library && to_download.len() < AUTO_LIMIT;
        let status = if in_library || auto { "queued" } else { "new" };
        st.db.add_subscription_item(id, &e.id, &e.title, &e.url, e.duration, status)?;
        if auto {
            to_download.push(e.clone());
        }
    }
    if !to_download.is_empty() {
        downloader::enqueue(app, to_download, vec![Quality::parse(&sub.quality)])?;
    }
    st.db.mark_subscription_checked(id, None)?;
    notify(app);
    Ok(fresh.len())
}

/// Memeriksa semua langganan satu per satu.
pub async fn check_all(app: &AppHandle) -> AppResult<usize> {
    if CHECKING.swap(true, Ordering::SeqCst) {
        return Err(AppError::Other("Pemeriksaan langganan sedang berjalan.".into()));
    }
    let subs = state(app).db.list_subscriptions().unwrap_or_default();
    let mut total = 0;
    for s in subs {
        if let Ok(n) = check_one(app, s.id).await {
            total += n;
        }
    }
    CHECKING.store(false, Ordering::SeqCst);
    Ok(total)
}

pub fn start_worker(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(90)).await;
        loop {
            let due = state(&app).db.list_subscriptions().unwrap_or_default().iter().any(|s| {
                s.last_checked_at.map(|t| crate::db::now_ms() - t >= INTERVAL.as_millis() as i64).unwrap_or(true)
            });
            if due && crate::tools::status().ready {
                let _ = check_all(&app).await;
            }
            tokio::time::sleep(Duration::from_secs(10 * 60)).await;
        }
    });
}

pub fn items(app: &AppHandle, id: i64) -> AppResult<Vec<SubscriptionItem>> {
    state(app).db.list_subscription_items(id)
}

/// Mengunduh satu video baru dari langganan.
pub fn download_item(app: &AppHandle, id: i64, video_id: &str) -> AppResult<()> {
    let st = state(app);
    let sub = st.db.get_subscription(id)?;
    let item = st
        .db
        .list_subscription_items(id)?
        .into_iter()
        .find(|i| i.video_id == video_id)
        .ok_or_else(|| AppError::NotFound("video langganan".into()))?;
    let entry = ytdlp::Entry {
        id: item.video_id.clone(),
        title: item.title.clone(),
        url: item.url.clone(),
        duration: item.duration,
        playlist_title: None,
        heights: vec![],
    };
    downloader::enqueue(app, vec![entry], vec![Quality::parse(&sub.quality)])?;
    st.db.set_subscription_item_status(id, video_id, "queued")?;
    notify(app);
    Ok(())
}

pub fn skip_item(app: &AppHandle, id: i64, video_id: &str) -> AppResult<()> {
    state(app).db.set_subscription_item_status(id, video_id, "skipped")?;
    notify(app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_channel_urls() {
        assert_eq!(normalize("https://www.youtube.com/@kodesantai").0, "https://www.youtube.com/@kodesantai/videos");
        assert_eq!(normalize("https://www.youtube.com/@kodesantai/shorts").0, "https://www.youtube.com/@kodesantai/videos");
        assert_eq!(normalize("https://youtube.com/channel/UC123/featured").0, "https://youtube.com/channel/UC123/videos");
        assert_eq!(normalize("https://www.youtube.com/@x/videos").1, "channel");
        let (u, k) = normalize("https://www.youtube.com/playlist?list=PL1");
        assert_eq!((u.as_str(), k), ("https://www.youtube.com/playlist?list=PL1", "playlist"));
        assert_eq!(normalize("https://vimeo.com/channels/staffpicks").1, "playlist");
    }

    #[test]
    fn cleans_titles() {
        assert_eq!(clean_title("Kode Santai - Videos"), "Kode Santai");
        assert_eq!(clean_title("Playlist bagus"), "Playlist bagus");
    }
}
