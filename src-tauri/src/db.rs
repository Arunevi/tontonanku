//! Lapisan penyimpanan metadata (SQLite via rusqlite).

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE IF NOT EXISTS videos (
    id              TEXT PRIMARY KEY,
    source_url      TEXT NOT NULL,
    title           TEXT NOT NULL,
    channel         TEXT NOT NULL DEFAULT '',
    channel_id      TEXT NOT NULL DEFAULT '',
    description     TEXT NOT NULL DEFAULT '',
    duration        REAL NOT NULL DEFAULT 0,
    width           INTEGER,
    height          INTEGER,
    filesize        INTEGER NOT NULL DEFAULT 0,
    file_path       TEXT NOT NULL,
    thumbnail_path  TEXT,
    subtitles       TEXT NOT NULL DEFAULT '[]',
    audio_only      INTEGER NOT NULL DEFAULT 0,
    upload_date     TEXT,
    downloaded_at   INTEGER NOT NULL,
    last_position   REAL NOT NULL DEFAULT 0,
    last_played_at  INTEGER,
    favorite        INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_videos_channel ON videos(channel);
CREATE INDEX IF NOT EXISTS idx_videos_downloaded ON videos(downloaded_at);

CREATE TABLE IF NOT EXISTS collections (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS collection_items (
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    video_id      TEXT NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
    added_at      INTEGER NOT NULL,
    PRIMARY KEY (collection_id, video_id)
);

CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#, r#"
-- Satu video bisa punya beberapa berkas (resolusi berbeda, atau audio saja).
ALTER TABLE videos ADD COLUMN available_heights TEXT;
CREATE TABLE IF NOT EXISTS video_files (
    video_id    TEXT NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
    label       TEXT NOT NULL,
    width       INTEGER,
    height      INTEGER,
    file_path   TEXT NOT NULL,
    filesize    INTEGER NOT NULL DEFAULT 0,
    vcodec      TEXT,
    acodec      TEXT,
    fps         REAL,
    created_at  INTEGER NOT NULL,
    PRIMARY KEY (video_id, label)
);
INSERT OR IGNORE INTO video_files (video_id, label, width, height, file_path, filesize, created_at)
    SELECT id,
           CASE WHEN audio_only = 1 THEN 'audio' WHEN height IS NOT NULL THEN height || 'p' ELSE 'best' END,
           width, height, file_path, filesize, downloaded_at
    FROM videos;

-- Riwayat antrean unduhan, supaya tetap ada setelah aplikasi ditutup.
CREATE TABLE IF NOT EXISTS download_jobs (
    id          TEXT PRIMARY KEY,
    data        TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);

-- Subtitle yang gagal diunduh, dicoba lagi nanti.
CREATE TABLE IF NOT EXISTS subtitle_jobs (
    video_id         TEXT NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
    langs            TEXT NOT NULL,
    status           TEXT NOT NULL DEFAULT 'pending',
    attempts         INTEGER NOT NULL DEFAULT 0,
    last_error       TEXT,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,
    next_attempt_at  INTEGER NOT NULL,
    PRIMARY KEY (video_id, langs)
);
"#, r#"
-- Koleksi bertingkat: koleksi bisa berada di dalam koleksi lain.
ALTER TABLE collections ADD COLUMN parent_id INTEGER REFERENCES collections(id) ON DELETE CASCADE;
CREATE INDEX IF NOT EXISTS idx_collections_parent ON collections(parent_id);
"#, r#"
-- Resolusi di atas 1080p (VP9) kini ikut ditawarkan: hitung ulang dari .info.json.
UPDATE videos SET available_heights = NULL;
"#, r#"
-- Urutan manual (diatur dengan drag) untuk galeri dan tiap koleksi.
ALTER TABLE videos ADD COLUMN position INTEGER;
ALTER TABLE collection_items ADD COLUMN position INTEGER;
"#, r#"
-- Langganan kanal dan playlist: video baru diperiksa berkala.
CREATE TABLE IF NOT EXISTS subscriptions (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    url              TEXT NOT NULL UNIQUE,
    title            TEXT NOT NULL,
    kind             TEXT NOT NULL DEFAULT 'channel',
    quality          TEXT NOT NULL DEFAULT 'best',
    auto_download    INTEGER NOT NULL DEFAULT 1,
    created_at       INTEGER NOT NULL,
    last_checked_at  INTEGER,
    last_error       TEXT
);
-- Video yang pernah terlihat di tiap langganan.
-- status: 'seen' (sudah ada saat berlangganan), 'new', 'queued', 'skipped'.
CREATE TABLE IF NOT EXISTS subscription_items (
    subscription_id  INTEGER NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
    video_id         TEXT NOT NULL,
    title            TEXT NOT NULL,
    url              TEXT NOT NULL,
    duration         REAL,
    status           TEXT NOT NULL DEFAULT 'seen',
    first_seen_at    INTEGER NOT NULL,
    PRIMARY KEY (subscription_id, video_id)
);
"#, r#"
-- Video di cadangan yang berkasnya belum ada di perangkat ini. Favorit, posisi tonton,
-- dan koleksinya dipasang begitu videonya diunduh atau diterima lagi.
CREATE TABLE IF NOT EXISTS pending_restore (
    video_id     TEXT PRIMARY KEY,
    data         TEXT NOT NULL,
    collections  TEXT NOT NULL DEFAULT '[]'
);
"#, r#"
-- Bab dan bagian sponsor tiap video (JSON, lihat marks.rs).
CREATE TABLE IF NOT EXISTS video_marks (
    video_id  TEXT PRIMARY KEY REFERENCES videos(id) ON DELETE CASCADE,
    data      TEXT NOT NULL
);
"#];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subtitle {
    pub lang: String,
    pub path: String,
}

/// Satu berkas media milik video (resolusi tertentu, atau audio saja).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VideoFile {
    /// "1080p", "720p", "audio", atau "best" untuk data lama tanpa tinggi.
    pub label: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub file_path: String,
    pub filesize: i64,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub fps: Option<f64>,
    pub created_at: i64,
}

impl VideoFile {
    pub fn label_for(height: Option<i64>, audio_only: bool) -> String {
        match (audio_only, height) {
            (true, _) => "audio".into(),
            (false, Some(h)) => format!("{h}p"),
            (false, None) => "best".into(),
        }
    }

    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(VideoFile {
            label: row.get("label")?,
            width: row.get("width")?,
            height: row.get("height")?,
            file_path: row.get("file_path")?,
            filesize: row.get("filesize")?,
            vcodec: row.get("vcodec")?,
            acodec: row.get("acodec")?,
            fps: row.get("fps")?,
            created_at: row.get("created_at")?,
        })
    }
}

/// Subtitle yang menunggu untuk diunduh ulang.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleJob {
    pub video_id: String,
    pub title: String,
    pub langs: String,
    /// "pending" | "running" | "failed"
    pub status: String,
    pub attempts: i64,
    pub last_error: Option<String>,
    pub created_at: i64,
    pub next_attempt_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Video {
    pub id: String,
    pub source_url: String,
    pub title: String,
    pub channel: String,
    pub channel_id: String,
    pub description: String,
    pub duration: f64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub filesize: i64,
    pub file_path: String,
    pub thumbnail_path: Option<String>,
    pub subtitles: Vec<Subtitle>,
    pub audio_only: bool,
    pub upload_date: Option<String>,
    pub downloaded_at: i64,
    pub last_position: f64,
    pub last_played_at: Option<i64>,
    pub favorite: bool,
    #[serde(default)]
    pub collection_ids: Vec<i64>,
    /// Semua berkas yang sudah diunduh untuk video ini.
    #[serde(default)]
    pub files: Vec<VideoFile>,
    /// Resolusi yang tersedia di sumber (kosong bila belum diketahui).
    #[serde(default)]
    pub available_heights: Vec<u32>,
}

impl Video {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        let subs: String = row.get("subtitles")?;
        let heights: Option<String> = row.get("available_heights")?;
        Ok(Video {
            id: row.get("id")?,
            source_url: row.get("source_url")?,
            title: row.get("title")?,
            channel: row.get("channel")?,
            channel_id: row.get("channel_id")?,
            description: row.get("description")?,
            duration: row.get("duration")?,
            width: row.get("width")?,
            height: row.get("height")?,
            filesize: row.get("filesize")?,
            file_path: row.get("file_path")?,
            thumbnail_path: row.get("thumbnail_path")?,
            subtitles: serde_json::from_str(&subs).unwrap_or_default(),
            audio_only: row.get::<_, i64>("audio_only")? != 0,
            upload_date: row.get("upload_date")?,
            downloaded_at: row.get("downloaded_at")?,
            last_position: row.get("last_position")?,
            last_played_at: row.get("last_played_at")?,
            favorite: row.get::<_, i64>("favorite")? != 0,
            collection_ids: Vec::new(),
            files: Vec::new(),
            available_heights: heights.and_then(|h| serde_json::from_str(&h).ok()).unwrap_or_default(),
        })
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    /// Koleksi induk (`None` untuk koleksi teratas).
    pub parent_id: Option<i64>,
    /// Jumlah video unik di koleksi ini beserta semua subkoleksinya.
    pub video_count: i64,
    /// Thumbnail video pertama, untuk sampul koleksi.
    pub cover_path: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SortBy {
    #[default]
    Newest,
    Title,
    Duration,
    RecentlyPlayed,
    /// Urutan yang diatur pengguna dengan drag. Video tanpa posisi (baru) tampil paling atas.
    Manual,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoQuery {
    pub search: Option<String>,
    pub channel: Option<String>,
    pub favorites_only: bool,
    pub collection_id: Option<i64>,
    pub sort: SortBy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub download_dir: String,
    pub default_quality: String,
    pub max_parallel: u32,
    pub theme: String,
    pub autoplay_next: bool,
    /// Fitur jaringan lokal (nonton bareng, kirim video). Mati sampai dinyalakan.
    #[serde(default)]
    pub lan_enabled: bool,
    /// Nama perangkat yang terlihat oleh perangkat lain di jaringan.
    #[serde(default)]
    pub device_name: String,
    /// Wi-Fi yang boleh dipakai untuk mengunduh. Kosong = semua jaringan boleh.
    #[serde(default)]
    pub wifi_allowed: Vec<String>,
    /// Jenis bagian YouTube yang dilompati otomatis (lihat `marks::CATEGORIES`). Kosong = mati.
    #[serde(default)]
    pub skip_segments: Vec<String>,
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        // Mode DELETE (bukan WAL): WAL memetakan berkas `-shm` ke memori (mmap), dan di
        // macOS akses ke pemetaan itu bisa memicu SIGBUS bila vnode-nya dicabut sistem.
        // Aplikasi ini hanya punya satu koneksi, jadi WAL tidak memberi keuntungan.
        conn.execute_batch(
            "PRAGMA journal_mode = DELETE; PRAGMA synchronous = NORMAL; PRAGMA mmap_size = 0; PRAGMA foreign_keys = ON;",
        )?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            conn.execute_batch(sql)?;
            conn.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
        }
        Ok(Db { conn: Mutex::new(conn) })
    }

    pub(crate) fn with<T>(&self, f: impl FnOnce(&Connection) -> AppResult<T>) -> AppResult<T> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Other("Database terkunci".into()))?;
        f(&conn)
    }

    // ---------- Pengaturan ----------

    pub fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        self.with(|c| {
            Ok(c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
                .optional()?)
        })
    }

    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO settings(key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
            Ok(())
        })
    }

    pub fn load_settings(&self, default_dir: &str) -> AppResult<Settings> {
        Ok(Settings {
            download_dir: self
                .get_setting("download_dir")?
                .unwrap_or_else(|| default_dir.to_string()),
            default_quality: self
                .get_setting("default_quality")?
                .unwrap_or_else(|| "best".into()),
            max_parallel: self
                .get_setting("max_parallel")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(2),
            theme: self.get_setting("theme")?.unwrap_or_else(|| "dark".into()),
            autoplay_next: self
                .get_setting("autoplay_next")?
                .map(|v| v == "1")
                .unwrap_or(true),
            lan_enabled: self.get_setting("lan_enabled")?.map(|v| v == "1").unwrap_or(false),
            device_name: self.get_setting("device_name")?.unwrap_or_default(),
            wifi_allowed: self
                .get_setting("wifi_allowed")?
                .and_then(|v| serde_json::from_str(&v).ok())
                .unwrap_or_default(),
            skip_segments: self
                .get_setting("skip_segments")?
                .and_then(|v| serde_json::from_str(&v).ok())
                .unwrap_or_else(|| vec!["sponsor".into()]),
        })
    }

    pub fn save_settings(&self, s: &Settings) -> AppResult<()> {
        self.set_setting("download_dir", &s.download_dir)?;
        self.set_setting("default_quality", &s.default_quality)?;
        self.set_setting("max_parallel", &s.max_parallel.to_string())?;
        self.set_setting("theme", &s.theme)?;
        self.set_setting("autoplay_next", if s.autoplay_next { "1" } else { "0" })?;
        self.set_setting("lan_enabled", if s.lan_enabled { "1" } else { "0" })?;
        self.set_setting("device_name", &s.device_name)?;
        self.set_setting("skip_segments", &serde_json::to_string(&s.skip_segments).unwrap_or_else(|_| "[]".into()))?;
        self.set_setting("wifi_allowed", &serde_json::to_string(&s.wifi_allowed).unwrap_or_else(|_| "[]".into()))?;
        Ok(())
    }

    // ---------- Video ----------

    pub fn upsert_video(&self, v: &Video) -> AppResult<()> {
        let subs = serde_json::to_string(&v.subtitles).unwrap_or_else(|_| "[]".into());
        self.with(|c| {
            c.execute(
                "INSERT INTO videos (id, source_url, title, channel, channel_id, description, duration,
                    width, height, filesize, file_path, thumbnail_path, subtitles, audio_only,
                    upload_date, downloaded_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                 ON CONFLICT(id) DO UPDATE SET
                    source_url = excluded.source_url, title = excluded.title,
                    channel = excluded.channel, channel_id = excluded.channel_id,
                    description = excluded.description, duration = excluded.duration,
                    width = excluded.width, height = excluded.height, filesize = excluded.filesize,
                    file_path = excluded.file_path, thumbnail_path = excluded.thumbnail_path,
                    subtitles = excluded.subtitles, audio_only = excluded.audio_only,
                    upload_date = excluded.upload_date, downloaded_at = excluded.downloaded_at",
                params![
                    v.id, v.source_url, v.title, v.channel, v.channel_id, v.description,
                    v.duration, v.width, v.height, v.filesize, v.file_path, v.thumbnail_path,
                    subs, v.audio_only as i64, v.upload_date, v.downloaded_at
                ],
            )?;
            if !v.available_heights.is_empty() {
                c.execute(
                    "UPDATE videos SET available_heights = ?2 WHERE id = ?1",
                    params![v.id, serde_json::to_string(&v.available_heights).unwrap_or_default()],
                )?;
            }
            for f in &v.files {
                insert_file(c, &v.id, f)?;
            }
            crate::backup::apply_pending(c, &v.id)?;
            Ok(())
        })
    }

    /// Menambah (atau mengganti) satu berkas resolusi untuk video yang sudah ada.
    pub fn add_file(&self, video_id: &str, f: &VideoFile) -> AppResult<()> {
        self.with(|c| insert_file(c, video_id, f))
    }

    pub fn get_file(&self, video_id: &str, label: &str) -> AppResult<Option<VideoFile>> {
        self.with(|c| {
            Ok(c.query_row(
                "SELECT * FROM video_files WHERE video_id = ?1 AND label = ?2",
                params![video_id, label],
                VideoFile::from_row,
            )
            .optional()?)
        })
    }

    /// Menghapus satu berkas dari pustaka. Bila itu berkas utama, berkas lain
    /// (resolusi tertinggi) dijadikan berkas utama. Mengembalikan `false` bila
    /// berkas itu satu-satunya (hapus videonya saja).
    pub fn remove_file(&self, video_id: &str, label: &str) -> AppResult<bool> {
        self.with(|c| {
            let files = files_for(c, video_id)?;
            if files.len() <= 1 {
                return Ok(false);
            }
            let Some(target) = files.iter().find(|f| f.label == label) else {
                return Err(AppError::NotFound(format!("berkas {label}")));
            };
            c.execute("DELETE FROM video_files WHERE video_id = ?1 AND label = ?2", params![video_id, label])?;
            let primary: String = c.query_row("SELECT file_path FROM videos WHERE id = ?1", [video_id], |r| r.get(0))?;
            if primary == target.file_path {
                if let Some(next) = files.iter().find(|f| f.label != label) {
                    c.execute(
                        "UPDATE videos SET file_path = ?2, width = ?3, height = ?4, filesize = ?5, audio_only = ?6 WHERE id = ?1",
                        params![video_id, next.file_path, next.width, next.height, next.filesize, (next.label == "audio") as i64],
                    )?;
                }
            }
            Ok(true)
        })
    }

    pub fn set_available_heights(&self, video_id: &str, heights: &[u32]) -> AppResult<()> {
        self.with(|c| {
            c.execute(
                "UPDATE videos SET available_heights = ?2 WHERE id = ?1",
                params![video_id, serde_json::to_string(heights).unwrap_or_default()],
            )?;
            Ok(())
        })
    }

    pub fn set_subtitles(&self, video_id: &str, subs: &[Subtitle]) -> AppResult<()> {
        self.with(|c| {
            c.execute(
                "UPDATE videos SET subtitles = ?2 WHERE id = ?1",
                params![video_id, serde_json::to_string(subs).unwrap_or_else(|_| "[]".into())],
            )?;
            Ok(())
        })
    }

    pub fn set_thumbnail(&self, video_id: &str, path: Option<&str>) -> AppResult<()> {
        self.with(|c| {
            c.execute("UPDATE videos SET thumbnail_path = ?2 WHERE id = ?1", params![video_id, path])?;
            Ok(())
        })
    }

    /// Mengganti satu berkas video (mis. MKV yang sudah diubah ke MP4) di tempatnya:
    /// baris resolusinya dan, bila itu berkas utama, berkas utama video.
    pub fn replace_file(&self, video_id: &str, old_path: &str, f: &VideoFile) -> AppResult<()> {
        self.with(|c| {
            c.execute(
                "UPDATE video_files SET file_path = ?3, filesize = ?4, vcodec = ?5, acodec = ?6
                 WHERE video_id = ?1 AND file_path = ?2",
                params![video_id, old_path, f.file_path, f.filesize, f.vcodec, f.acodec],
            )?;
            c.execute(
                "UPDATE videos SET file_path = ?3, filesize = ?4 WHERE id = ?1 AND file_path = ?2",
                params![video_id, old_path, f.file_path, f.filesize],
            )?;
            Ok(())
        })
    }

    // ---------- Riwayat unduhan ----------

    pub fn save_job(&self, id: &str, data: &str, created_at: i64) -> AppResult<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO download_jobs(id, data, created_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET data = excluded.data",
                params![id, data, created_at],
            )?;
            Ok(())
        })
    }

    pub fn delete_jobs(&self, ids: &[String]) -> AppResult<()> {
        self.with(|c| {
            let mut stmt = c.prepare_cached("DELETE FROM download_jobs WHERE id = ?1")?;
            for id in ids {
                stmt.execute([id])?;
            }
            Ok(())
        })
    }

    /// Memuat riwayat (paling lama dulu) dan membuang entri yang terlalu tua
    /// bila jumlahnya melewati `keep`.
    pub fn load_jobs(&self, keep: usize) -> AppResult<Vec<String>> {
        self.with(|c| {
            c.execute(
                "DELETE FROM download_jobs WHERE id NOT IN
                    (SELECT id FROM download_jobs ORDER BY created_at DESC LIMIT ?1)",
                [keep as i64],
            )?;
            let mut stmt = c.prepare("SELECT data FROM download_jobs ORDER BY created_at ASC")?;
            let rows = stmt.query_map([], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
            Ok(rows)
        })
    }

    // ---------- Antrean subtitle ----------

    pub fn queue_subtitles(&self, video_id: &str, langs: &str, error: Option<&str>, next_attempt_at: i64) -> AppResult<()> {
        self.with(|c| {
            let now = now_ms();
            c.execute(
                "INSERT INTO subtitle_jobs(video_id, langs, status, attempts, last_error, created_at, updated_at, next_attempt_at)
                 VALUES (?1, ?2, 'pending', 0, ?3, ?4, ?4, ?5)
                 ON CONFLICT(video_id, langs) DO UPDATE SET status = 'pending', last_error = excluded.last_error,
                    updated_at = excluded.updated_at, next_attempt_at = excluded.next_attempt_at",
                params![video_id, langs, error, now, next_attempt_at],
            )?;
            Ok(())
        })
    }

    pub fn update_subtitle_job(
        &self,
        video_id: &str,
        langs: &str,
        status: &str,
        error: Option<&str>,
        next_attempt_at: i64,
        bump_attempts: bool,
    ) -> AppResult<()> {
        self.with(|c| {
            c.execute(
                "UPDATE subtitle_jobs SET status = ?3, last_error = COALESCE(?4, last_error), next_attempt_at = ?5,
                    attempts = attempts + ?6, updated_at = ?7 WHERE video_id = ?1 AND langs = ?2",
                params![video_id, langs, status, error, next_attempt_at, bump_attempts as i64, now_ms()],
            )?;
            Ok(())
        })
    }

    pub fn remove_subtitle_job(&self, video_id: &str, langs: &str) -> AppResult<()> {
        self.with(|c| {
            c.execute("DELETE FROM subtitle_jobs WHERE video_id = ?1 AND langs = ?2", params![video_id, langs])?;
            Ok(())
        })
    }

    pub fn list_subtitle_jobs(&self) -> AppResult<Vec<SubtitleJob>> {
        self.with(|c| {
            let mut stmt = c.prepare(
                "SELECT s.video_id, v.title, s.langs, s.status, s.attempts, s.last_error, s.created_at, s.next_attempt_at
                 FROM subtitle_jobs s JOIN videos v ON v.id = s.video_id ORDER BY s.created_at ASC",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(SubtitleJob {
                        video_id: r.get(0)?,
                        title: r.get(1)?,
                        langs: r.get(2)?,
                        status: r.get(3)?,
                        attempts: r.get(4)?,
                        last_error: r.get(5)?,
                        created_at: r.get(6)?,
                        next_attempt_at: r.get(7)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    /// Subtitle tertunda yang waktunya dicoba lagi (status lari dianggap tertunda
    /// bila aplikasi sempat ditutup di tengah jalan).
    pub fn reset_running_subtitle_jobs(&self) -> AppResult<()> {
        self.with(|c| {
            c.execute("UPDATE subtitle_jobs SET status = 'pending' WHERE status = 'running'", [])?;
            Ok(())
        })
    }

    pub fn get_video(&self, id: &str) -> AppResult<Video> {
        self.with(|c| {
            let mut v = c
                .query_row("SELECT * FROM videos WHERE id = ?1", [id], Video::from_row)
                .optional()?
                .ok_or_else(|| AppError::NotFound(format!("video {id}")))?;
            v.collection_ids = collection_ids_for(c, id)?;
            v.files = files_for(c, id)?;
            Ok(v)
        })
    }

    pub fn video_exists(&self, id: &str) -> AppResult<bool> {
        self.with(|c| {
            Ok(c.query_row("SELECT 1 FROM videos WHERE id = ?1", [id], |_| Ok(()))
                .optional()?
                .is_some())
        })
    }

    pub fn list_videos(&self, q: &VideoQuery) -> AppResult<Vec<Video>> {
        let mut sql = String::from("SELECT v.* FROM videos v");
        let mut conds: Vec<String> = Vec::new();
        let mut args: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        let mut collection_arg = None;
        if let Some(cid) = q.collection_id {
            // Koleksi induk menampilkan juga semua video di subkoleksinya.
            args.push(Box::new(cid));
            let n = args.len();
            collection_arg = Some(n);
            conds.push(format!(
                "v.id IN (WITH RECURSIVE sub(id) AS (SELECT ?{n} UNION SELECT c.id FROM collections c JOIN sub ON c.parent_id = sub.id)
                 SELECT video_id FROM collection_items WHERE collection_id IN (SELECT id FROM sub))"
            ));
        }
        if let Some(s) = q.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            args.push(Box::new(format!("%{}%", s.to_lowercase())));
            let n = args.len();
            conds.push(format!("(lower(v.title) LIKE ?{n} OR lower(v.channel) LIKE ?{n})"));
        }
        if let Some(ch) = q.channel.as_deref().filter(|s| !s.is_empty()) {
            args.push(Box::new(ch.to_string()));
            conds.push(format!("v.channel = ?{}", args.len()));
        }
        if q.favorites_only {
            conds.push("v.favorite = 1".into());
        }
        if !conds.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&conds.join(" AND "));
        }
        let manual = match collection_arg {
            Some(n) => format!(
                " ORDER BY {pos} IS NOT NULL, {pos}, v.downloaded_at DESC",
                pos = format!(
                    "(SELECT MIN(ci.position) FROM collection_items ci WHERE ci.video_id = v.id AND ci.collection_id IN
                      (WITH RECURSIVE sub(id) AS (SELECT ?{n} UNION SELECT c.id FROM collections c JOIN sub ON c.parent_id = sub.id) SELECT id FROM sub))"
                )
            ),
            None => " ORDER BY v.position IS NOT NULL, v.position, v.downloaded_at DESC".to_string(),
        };
        sql.push_str(match q.sort {
            SortBy::Newest => " ORDER BY v.downloaded_at DESC",
            SortBy::Title => " ORDER BY v.title COLLATE NOCASE ASC",
            SortBy::Duration => " ORDER BY v.duration DESC",
            SortBy::RecentlyPlayed => " ORDER BY v.last_played_at IS NULL, v.last_played_at DESC",
            SortBy::Manual => &manual,
        });

        self.with(|c| {
            let mut stmt = c.prepare(&sql)?;
            let params = rusqlite::params_from_iter(args.iter().map(|b| b.as_ref()));
            let mut videos = stmt
                .query_map(params, Video::from_row)?
                .collect::<Result<Vec<_>, _>>()?;
            for v in videos.iter_mut() {
                v.collection_ids = collection_ids_for(c, &v.id)?;
                v.files = files_for(c, &v.id)?;
            }
            Ok(videos)
        })
    }

    pub fn list_channels(&self) -> AppResult<Vec<String>> {
        self.with(|c| {
            let mut stmt = c.prepare(
                "SELECT DISTINCT channel FROM videos WHERE channel != '' ORDER BY channel COLLATE NOCASE",
            )?;
            let rows = stmt.query_map([], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
            Ok(rows)
        })
    }

    pub fn set_favorite(&self, id: &str, favorite: bool) -> AppResult<()> {
        self.with(|c| {
            c.execute("UPDATE videos SET favorite = ?2 WHERE id = ?1", params![id, favorite as i64])?;
            Ok(())
        })
    }

    pub fn save_position(&self, id: &str, position: f64) -> AppResult<()> {
        self.with(|c| {
            c.execute(
                "UPDATE videos SET last_position = ?2, last_played_at = ?3 WHERE id = ?1",
                params![id, position, now_ms()],
            )?;
            Ok(())
        })
    }

    pub fn delete_video(&self, id: &str) -> AppResult<()> {
        self.with(|c| {
            c.execute("DELETE FROM videos WHERE id = ?1", [id])?;
            Ok(())
        })
    }

    // ---------- Koleksi ----------

    pub fn list_collections(&self) -> AppResult<Vec<Collection>> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT id, name, created_at, parent_id FROM collections ORDER BY created_at DESC")?;
            let mut cols = stmt
                .query_map([], |r| {
                    Ok(Collection {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        created_at: r.get(2)?,
                        parent_id: r.get(3)?,
                        video_count: 0,
                        cover_path: None,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            // Isi tiap koleksi (paling lama ditambahkan dulu, untuk sampul).
            let mut stmt = c.prepare(
                "SELECT ci.collection_id, ci.video_id, v.thumbnail_path FROM collection_items ci
                 JOIN videos v ON v.id = ci.video_id ORDER BY ci.added_at ASC",
            )?;
            let items = stmt
                .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            let parents: std::collections::HashMap<i64, Option<i64>> = cols.iter().map(|c| (c.id, c.parent_id)).collect();
            for col in cols.iter_mut() {
                let subtree = subtree_of(col.id, &parents);
                let mut seen = std::collections::HashSet::new();
                for (cid, vid, thumb) in &items {
                    if subtree.contains(cid) && seen.insert(vid.clone()) {
                        if col.cover_path.is_none() {
                            col.cover_path = thumb.clone();
                        }
                    }
                }
                col.video_count = seen.len() as i64;
            }
            Ok(cols)
        })
    }

    pub fn create_collection(&self, name: &str, parent_id: Option<i64>) -> AppResult<i64> {
        self.with(|c| {
            if let Some(pid) = parent_id {
                let exists = c.query_row("SELECT 1 FROM collections WHERE id = ?1", [pid], |_| Ok(())).optional()?;
                if exists.is_none() {
                    return Err(AppError::NotFound("koleksi induk".into()));
                }
            }
            c.execute(
                "INSERT INTO collections(name, created_at, parent_id) VALUES (?1, ?2, ?3)",
                params![name, now_ms(), parent_id],
            )?;
            Ok(c.last_insert_rowid())
        })
    }

    /// Memindahkan koleksi ke induk lain (`None` = koleksi teratas).
    pub fn move_collection(&self, id: i64, parent_id: Option<i64>) -> AppResult<()> {
        self.with(|c| {
            if let Some(pid) = parent_id {
                let mut stmt = c.prepare("SELECT id, parent_id FROM collections")?;
                let parents: std::collections::HashMap<i64, Option<i64>> = stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<Result<_, _>>()?;
                if !parents.contains_key(&pid) {
                    return Err(AppError::NotFound("koleksi induk".into()));
                }
                if subtree_of(id, &parents).contains(&pid) {
                    return Err(AppError::Other("Koleksi tidak bisa dipindah ke dalam dirinya sendiri atau subkoleksinya.".into()));
                }
            }
            c.execute("UPDATE collections SET parent_id = ?2 WHERE id = ?1", params![id, parent_id])?;
            Ok(())
        })
    }

    pub fn rename_collection(&self, id: i64, name: &str) -> AppResult<()> {
        self.with(|c| {
            c.execute("UPDATE collections SET name = ?2 WHERE id = ?1", params![id, name])?;
            Ok(())
        })
    }

    /// Menghapus koleksi. Subkoleksinya tidak ikut terhapus, tetapi naik satu tingkat.
    pub fn delete_collection(&self, id: i64) -> AppResult<()> {
        self.with(|c| {
            c.execute(
                "UPDATE collections SET parent_id = (SELECT parent_id FROM collections WHERE id = ?1) WHERE parent_id = ?1",
                [id],
            )?;
            c.execute("DELETE FROM collections WHERE id = ?1", [id])?;
            Ok(())
        })
    }

    /// Menyimpan urutan manual galeri. `ids` boleh hanya sebagian (mis. hasil filter Favorit):
    /// video itu disusun ulang di antara tempat yang mereka tempati, video lain tetap di tempatnya.
    pub fn reorder_videos(&self, ids: &[String]) -> AppResult<()> {
        let all = self.list_videos(&VideoQuery { sort: SortBy::Manual, ..Default::default() })?;
        let order = merge_order(all.iter().map(|v| v.id.clone()).collect(), ids);
        self.with(|c| {
            let tx = c.unchecked_transaction()?;
            for (i, id) in order.iter().enumerate() {
                tx.execute("UPDATE videos SET position = ?2 WHERE id = ?1", params![id, i as i64])?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    /// Menyimpan urutan manual koleksi (termasuk video dari subkoleksinya).
    pub fn reorder_collection(&self, collection_id: i64, ids: &[String]) -> AppResult<()> {
        let all = self.list_videos(&VideoQuery {
            sort: SortBy::Manual,
            collection_id: Some(collection_id),
            ..Default::default()
        })?;
        let order = merge_order(all.iter().map(|v| v.id.clone()).collect(), ids);
        let tree = self.with(|c| {
            let mut stmt = c.prepare("SELECT id, parent_id FROM collections")?;
            let parents = stmt
                .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)))?
                .collect::<Result<std::collections::HashMap<_, _>, _>>()?;
            Ok(subtree_of(collection_id, &parents))
        })?;
        self.with(|c| {
            let tx = c.unchecked_transaction()?;
            for (i, id) in order.iter().enumerate() {
                for cid in &tree {
                    tx.execute(
                        "UPDATE collection_items SET position = ?3 WHERE collection_id = ?1 AND video_id = ?2",
                        params![cid, id, i as i64],
                    )?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn set_in_collection(&self, collection_id: i64, video_id: &str, present: bool) -> AppResult<()> {
        self.with(|c| {
            if present {
                c.execute(
                    "INSERT OR IGNORE INTO collection_items(collection_id, video_id, added_at)
                     VALUES (?1, ?2, ?3)",
                    params![collection_id, video_id, now_ms()],
                )?;
            } else {
                c.execute(
                    "DELETE FROM collection_items WHERE collection_id = ?1 AND video_id = ?2",
                    params![collection_id, video_id],
                )?;
            }
            Ok(())
        })
    }
}

// ---------- Langganan ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: i64,
    pub url: String,
    pub title: String,
    /// "channel" | "playlist"
    pub kind: String,
    pub quality: String,
    pub auto_download: bool,
    pub created_at: i64,
    pub last_checked_at: Option<i64>,
    pub last_error: Option<String>,
    /// Video baru yang belum diunduh atau diabaikan.
    pub new_count: i64,
    pub item_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionItem {
    pub subscription_id: i64,
    pub video_id: String,
    pub title: String,
    pub url: String,
    pub duration: Option<f64>,
    pub status: String,
    pub first_seen_at: i64,
    /// Sudah ada di galeri.
    pub downloaded: bool,
}

impl Db {
    pub fn list_subscriptions(&self) -> AppResult<Vec<Subscription>> {
        self.with(|c| {
            let mut stmt = c.prepare(
                "SELECT s.id, s.url, s.title, s.kind, s.quality, s.auto_download, s.created_at, s.last_checked_at, s.last_error,
                    (SELECT COUNT(*) FROM subscription_items i WHERE i.subscription_id = s.id AND i.status = 'new'
                        AND NOT EXISTS (SELECT 1 FROM videos v WHERE v.id = i.video_id)),
                    (SELECT COUNT(*) FROM subscription_items i WHERE i.subscription_id = s.id)
                 FROM subscriptions s ORDER BY s.title COLLATE NOCASE",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(Subscription {
                        id: r.get(0)?,
                        url: r.get(1)?,
                        title: r.get(2)?,
                        kind: r.get(3)?,
                        quality: r.get(4)?,
                        auto_download: r.get::<_, i64>(5)? != 0,
                        created_at: r.get(6)?,
                        last_checked_at: r.get(7)?,
                        last_error: r.get(8)?,
                        new_count: r.get(9)?,
                        item_count: r.get(10)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn get_subscription(&self, id: i64) -> AppResult<Subscription> {
        self.list_subscriptions()?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| AppError::NotFound("langganan".into()))
    }

    pub fn subscription_by_url(&self, url: &str) -> AppResult<Option<i64>> {
        self.with(|c| Ok(c.query_row("SELECT id FROM subscriptions WHERE url = ?1", [url], |r| r.get(0)).optional()?))
    }

    pub fn create_subscription(&self, url: &str, title: &str, kind: &str, quality: &str, auto_download: bool) -> AppResult<i64> {
        self.with(|c| {
            c.execute(
                "INSERT INTO subscriptions(url, title, kind, quality, auto_download, created_at, last_checked_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![url, title, kind, quality, auto_download as i64, now_ms()],
            )?;
            Ok(c.last_insert_rowid())
        })
    }

    pub fn update_subscription(&self, id: i64, quality: &str, auto_download: bool) -> AppResult<()> {
        self.with(|c| {
            c.execute(
                "UPDATE subscriptions SET quality = ?2, auto_download = ?3 WHERE id = ?1",
                params![id, quality, auto_download as i64],
            )?;
            Ok(())
        })
    }

    pub fn mark_subscription_checked(&self, id: i64, error: Option<&str>) -> AppResult<()> {
        self.with(|c| {
            c.execute(
                "UPDATE subscriptions SET last_checked_at = ?2, last_error = ?3 WHERE id = ?1",
                params![id, now_ms(), error],
            )?;
            Ok(())
        })
    }

    pub fn delete_subscription(&self, id: i64) -> AppResult<()> {
        self.with(|c| {
            c.execute("DELETE FROM subscriptions WHERE id = ?1", [id])?;
            Ok(())
        })
    }

    /// ID video yang sudah pernah dicatat untuk langganan ini.
    pub fn subscription_known_ids(&self, id: i64) -> AppResult<std::collections::HashSet<String>> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT video_id FROM subscription_items WHERE subscription_id = ?1")?;
            let ids = stmt.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            Ok(ids)
        })
    }

    pub fn add_subscription_item(&self, id: i64, video_id: &str, title: &str, url: &str, duration: Option<f64>, status: &str) -> AppResult<()> {
        self.with(|c| {
            c.execute(
                "INSERT OR IGNORE INTO subscription_items(subscription_id, video_id, title, url, duration, status, first_seen_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, video_id, title, url, duration, status, now_ms()],
            )?;
            Ok(())
        })
    }

    pub fn set_subscription_item_status(&self, id: i64, video_id: &str, status: &str) -> AppResult<()> {
        self.with(|c| {
            c.execute(
                "UPDATE subscription_items SET status = ?3 WHERE subscription_id = ?1 AND video_id = ?2",
                params![id, video_id, status],
            )?;
            Ok(())
        })
    }

    /// Video terbaru dari satu langganan (yang 'seen' saat berlangganan tidak ikut).
    pub fn list_subscription_items(&self, id: i64) -> AppResult<Vec<SubscriptionItem>> {
        self.with(|c| {
            let mut stmt = c.prepare(
                "SELECT i.subscription_id, i.video_id, i.title, i.url, i.duration, i.status, i.first_seen_at,
                    EXISTS (SELECT 1 FROM videos v WHERE v.id = i.video_id)
                 FROM subscription_items i WHERE i.subscription_id = ?1 AND i.status != 'seen'
                 ORDER BY i.first_seen_at DESC, i.rowid ASC LIMIT 200",
            )?;
            let rows = stmt
                .query_map([id], |r| {
                    Ok(SubscriptionItem {
                        subscription_id: r.get(0)?,
                        video_id: r.get(1)?,
                        title: r.get(2)?,
                        url: r.get(3)?,
                        duration: r.get(4)?,
                        status: r.get(5)?,
                        first_seen_at: r.get(6)?,
                        downloaded: r.get::<_, i64>(7)? != 0,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    // ---------- Ganti nama ----------

    pub fn set_title(&self, id: &str, title: &str) -> AppResult<()> {
        self.with(|c| {
            let n = c.execute("UPDATE videos SET title = ?2 WHERE id = ?1", params![id, title])?;
            if n == 0 {
                return Err(AppError::NotFound(format!("video {id}")));
            }
            Ok(())
        })
    }

    /// Mengganti path semua berkas milik video setelah berkasnya diganti nama di disk.
    /// `map` berisi pasangan (path lama, path baru).
    pub fn replace_paths(&self, id: &str, map: &[(String, String)]) -> AppResult<()> {
        let swap = |p: &str| map.iter().find(|(a, _)| a == p).map(|(_, b)| b.clone()).unwrap_or_else(|| p.to_string());
        let v = self.get_video(id)?;
        let mut conn = self.conn.lock().map_err(|_| AppError::Other("Database terkunci".into()))?;
        let tx = conn.transaction()?;
        let subs: Vec<Subtitle> = v.subtitles.iter().map(|s| Subtitle { lang: s.lang.clone(), path: swap(&s.path) }).collect();
        tx.execute(
            "UPDATE videos SET file_path = ?2, thumbnail_path = ?3, subtitles = ?4 WHERE id = ?1",
            params![
                id,
                swap(&v.file_path),
                v.thumbnail_path.as_deref().map(swap),
                serde_json::to_string(&subs).unwrap_or_else(|_| "[]".into())
            ],
        )?;
        for f in &v.files {
            tx.execute(
                "UPDATE video_files SET file_path = ?3 WHERE video_id = ?1 AND label = ?2",
                params![id, f.label, swap(&f.file_path)],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

/// Menyusun ulang `subset` di antara posisi yang mereka tempati di `all`.
/// ID di `subset` yang belum ada di `all` diabaikan.
fn merge_order(all: Vec<String>, subset: &[String]) -> Vec<String> {
    let wanted: std::collections::HashSet<&String> = subset.iter().collect();
    let present: std::collections::HashSet<&String> = all.iter().collect();
    let mut next = subset.iter().filter(|id| present.contains(id));
    all.iter()
        .map(|id| if wanted.contains(id) { next.next().cloned().unwrap_or_else(|| id.clone()) } else { id.clone() })
        .collect()
}

/// ID koleksi beserta semua keturunannya.
fn subtree_of(root: i64, parents: &std::collections::HashMap<i64, Option<i64>>) -> std::collections::HashSet<i64> {
    let mut out = std::collections::HashSet::from([root]);
    loop {
        let before = out.len();
        for (id, parent) in parents {
            if parent.map(|p| out.contains(&p)).unwrap_or(false) {
                out.insert(*id);
            }
        }
        if out.len() == before {
            return out;
        }
    }
}

fn files_for(c: &Connection, video_id: &str) -> AppResult<Vec<VideoFile>> {
    let mut stmt = c.prepare_cached(
        "SELECT * FROM video_files WHERE video_id = ?1 ORDER BY label = 'audio', COALESCE(height, 0) DESC",
    )?;
    let files = stmt.query_map([video_id], VideoFile::from_row)?.collect::<Result<Vec<_>, _>>()?;
    Ok(files)
}

fn insert_file(c: &Connection, video_id: &str, f: &VideoFile) -> AppResult<()> {
    c.execute(
        "INSERT INTO video_files (video_id, label, width, height, file_path, filesize, vcodec, acodec, fps, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(video_id, label) DO UPDATE SET width = excluded.width, height = excluded.height,
            file_path = excluded.file_path, filesize = excluded.filesize, vcodec = excluded.vcodec,
            acodec = excluded.acodec, fps = excluded.fps",
        params![video_id, f.label, f.width, f.height, f.file_path, f.filesize, f.vcodec, f.acodec, f.fps, f.created_at],
    )?;
    Ok(())
}

fn collection_ids_for(c: &Connection, video_id: &str) -> AppResult<Vec<i64>> {
    let mut stmt = c.prepare_cached("SELECT collection_id FROM collection_items WHERE video_id = ?1")?;
    let ids = stmt
        .query_map([video_id], |r| r.get(0))?
        .collect::<Result<Vec<i64>, _>>()?;
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: &str, title: &str, channel: &str) -> Video {
        Video {
            id: id.into(),
            source_url: format!("https://youtu.be/{id}"),
            title: title.into(),
            channel: channel.into(),
            channel_id: String::new(),
            description: String::new(),
            duration: 60.0,
            width: Some(1920),
            height: Some(1080),
            filesize: 1000,
            file_path: format!("/tmp/{id}.mp4"),
            thumbnail_path: None,
            subtitles: vec![],
            audio_only: false,
            upload_date: None,
            downloaded_at: now_ms(),
            last_position: 0.0,
            last_played_at: None,
            favorite: false,
            collection_ids: vec![],
            files: vec![],
            available_heights: vec![],
        }
    }

    #[test]
    fn merges_partial_order() {
        let all: Vec<String> = ["a", "b", "c", "d", "e"].iter().map(|s| s.to_string()).collect();
        let subset: Vec<String> = ["d", "b"].iter().map(|s| s.to_string()).collect();
        assert_eq!(merge_order(all, &subset), vec!["a", "d", "c", "b", "e"]);
    }

    #[test]
    fn migrates_old_library_to_files() {
        let dir = std::env::temp_dir().join(format!("ttk-mig-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("old.db");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(MIGRATIONS[0]).unwrap();
            c.execute(
                "INSERT INTO videos (id, source_url, title, file_path, height, width, filesize, downloaded_at)
                 VALUES ('x', 'u', 'Lama', '/tmp/x.mp4', 720, 1280, 99, 1)",
                [],
            )
            .unwrap();
            c.execute_batch("PRAGMA user_version = 1").unwrap();
        }
        let db = Db::open(&path).unwrap();
        let v = db.get_video("x").unwrap();
        assert_eq!(v.files.len(), 1);
        assert_eq!(v.files[0].label, "720p");
        assert_eq!(v.files[0].filesize, 99);
        assert!(v.available_heights.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn manual_order() {
        let dir = std::env::temp_dir().join(format!("ttk-order-{}", uuid::Uuid::new_v4()));
        let db = Db::open(&dir.join("t.db")).unwrap();
        for id in ["a", "b", "c"] {
            db.upsert_video(&sample(id, id, "K")).unwrap();
        }
        let ids = |q: &VideoQuery| db.list_videos(q).unwrap().into_iter().map(|v| v.id).collect::<Vec<_>>();
        let manual = VideoQuery { sort: SortBy::Manual, ..Default::default() };
        db.reorder_videos(&["c".into(), "a".into(), "b".into()]).unwrap();
        assert_eq!(ids(&manual), vec!["c", "a", "b"]);
        // Video baru (belum punya posisi) tampil paling atas.
        db.upsert_video(&sample("d", "d", "K")).unwrap();
        assert_eq!(ids(&manual), vec!["d", "c", "a", "b"]);

        let parent = db.create_collection("Musik", None).unwrap();
        let child = db.create_collection("Band", Some(parent)).unwrap();
        db.set_in_collection(parent, "a", true).unwrap();
        db.set_in_collection(child, "b", true).unwrap();
        db.set_in_collection(parent, "c", true).unwrap();
        let in_parent = VideoQuery { sort: SortBy::Manual, collection_id: Some(parent), ..Default::default() };
        db.reorder_collection(parent, &["b".into(), "c".into(), "a".into()]).unwrap();
        assert_eq!(ids(&in_parent), vec!["b", "c", "a"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn crud_and_filters() {
        let dir = std::env::temp_dir().join(format!("ttk-test-{}", uuid::Uuid::new_v4()));
        let db = Db::open(&dir.join("t.db")).unwrap();
        let mode: String = db.with(|c| Ok(c.query_row("PRAGMA journal_mode", [], |r| r.get(0))?)).unwrap();
        assert_eq!(mode, "delete");
        assert!(!dir.join("t.db-shm").exists());
        db.upsert_video(&sample("a", "Belajar Rust", "Kanal A")).unwrap();
        db.upsert_video(&sample("b", "Masak Rendang", "Kanal B")).unwrap();
        db.set_favorite("b", true).unwrap();

        let all = db.list_videos(&VideoQuery::default()).unwrap();
        assert_eq!(all.len(), 2);

        let q = VideoQuery { search: Some("rust".into()), ..Default::default() };
        assert_eq!(db.list_videos(&q).unwrap()[0].id, "a");

        let q = VideoQuery { favorites_only: true, ..Default::default() };
        assert_eq!(db.list_videos(&q).unwrap()[0].id, "b");

        let cid = db.create_collection("Akhir pekan", None).unwrap();
        db.set_in_collection(cid, "a", true).unwrap();
        let q = VideoQuery { collection_id: Some(cid), ..Default::default() };
        let res = db.list_videos(&q).unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].collection_ids, vec![cid]);
        assert_eq!(db.list_collections().unwrap()[0].video_count, 1);

        // Berkas dan resolusi tambahan.
        let file = |label: &str, h: i64, path: &str| VideoFile {
            label: label.into(),
            width: Some(h * 16 / 9),
            height: Some(h),
            file_path: path.into(),
            filesize: 10,
            vcodec: None,
            acodec: None,
            fps: None,
            created_at: now_ms(),
        };
        db.add_file("b", &file("1080p", 1080, "/tmp/b.mp4")).unwrap();
        db.add_file("b", &file("480p", 480, "/tmp/b 480p.mp4")).unwrap();
        db.set_available_heights("b", &[1080, 720, 480]).unwrap();
        let b = db.get_video("b").unwrap();
        assert_eq!(b.files.iter().map(|f| f.label.as_str()).collect::<Vec<_>>(), vec!["1080p", "480p"]);
        assert_eq!(b.available_heights, vec![1080, 720, 480]);
        assert!(db.remove_file("b", "1080p").unwrap());
        let b = db.get_video("b").unwrap();
        assert_eq!(b.file_path, "/tmp/b 480p.mp4");
        assert_eq!(b.height, Some(480));
        assert!(!db.remove_file("b", "480p").unwrap());

        // Riwayat unduhan tersimpan dan dipangkas.
        for i in 0..5 {
            db.save_job(&format!("j{i}"), &format!("{{\"n\":{i}}}"), i).unwrap();
        }
        db.save_job("j4", "{\"n\":44}", 4).unwrap();
        let jobs = db.load_jobs(3).unwrap();
        assert_eq!(jobs, vec!["{\"n\":2}", "{\"n\":3}", "{\"n\":44}"]);
        db.delete_jobs(&["j2".into()]).unwrap();
        assert_eq!(db.load_jobs(10).unwrap().len(), 2);

        // Antrean subtitle.
        db.queue_subtitles("b", "id,en", Some("HTTP 429"), 0).unwrap();
        let sj = db.list_subtitle_jobs().unwrap();
        assert_eq!(sj.len(), 1);
        assert_eq!(sj[0].title, "Masak Rendang");
        db.update_subtitle_job("b", "id,en", "failed", Some("lagi"), 5, true).unwrap();
        assert_eq!(db.list_subtitle_jobs().unwrap()[0].attempts, 1);
        db.remove_subtitle_job("b", "id,en").unwrap();
        assert!(db.list_subtitle_jobs().unwrap().is_empty());

        // Koleksi bertingkat: induk menampilkan isi subkoleksi.
        let music = db.create_collection("Musik", None).unwrap();
        let band = db.create_collection("Band A", Some(music)).unwrap();
        let album = db.create_collection("Album 1", Some(band)).unwrap();
        db.set_in_collection(album, "b", true).unwrap();
        db.set_in_collection(music, "b", true).unwrap();
        let q = VideoQuery { collection_id: Some(music), ..Default::default() };
        assert_eq!(db.list_videos(&q).unwrap().len(), 1);
        let cols = db.list_collections().unwrap();
        let get = |id: i64| cols.iter().find(|c| c.id == id).unwrap().clone();
        assert_eq!(get(music).video_count, 1);
        assert_eq!(get(band).video_count, 1);
        assert_eq!(get(band).parent_id, Some(music));
        assert!(db.move_collection(music, Some(album)).is_err());
        db.delete_collection(band).unwrap();
        let cols = db.list_collections().unwrap();
        assert_eq!(cols.iter().find(|c| c.id == album).unwrap().parent_id, Some(music));
        db.delete_collection(music).unwrap();
        db.delete_collection(album).unwrap();

        db.delete_video("a").unwrap();
        assert_eq!(db.list_collections().unwrap()[0].video_count, 0);
        assert_eq!(db.list_channels().unwrap(), vec!["Kanal B".to_string()]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
