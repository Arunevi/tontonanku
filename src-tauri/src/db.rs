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
"#];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subtitle {
    pub lang: String,
    pub path: String,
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
}

impl Video {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        let subs: String = row.get("subtitles")?;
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
        })
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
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

    fn with<T>(&self, f: impl FnOnce(&Connection) -> AppResult<T>) -> AppResult<T> {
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
        })
    }

    pub fn save_settings(&self, s: &Settings) -> AppResult<()> {
        self.set_setting("download_dir", &s.download_dir)?;
        self.set_setting("default_quality", &s.default_quality)?;
        self.set_setting("max_parallel", &s.max_parallel.to_string())?;
        self.set_setting("theme", &s.theme)?;
        self.set_setting("autoplay_next", if s.autoplay_next { "1" } else { "0" })?;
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

        if let Some(cid) = q.collection_id {
            sql.push_str(" JOIN collection_items ci ON ci.video_id = v.id");
            args.push(Box::new(cid));
            conds.push(format!("ci.collection_id = ?{}", args.len()));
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
        sql.push_str(match q.sort {
            SortBy::Newest => " ORDER BY v.downloaded_at DESC",
            SortBy::Title => " ORDER BY v.title COLLATE NOCASE ASC",
            SortBy::Duration => " ORDER BY v.duration DESC",
            SortBy::RecentlyPlayed => " ORDER BY v.last_played_at IS NULL, v.last_played_at DESC",
        });

        self.with(|c| {
            let mut stmt = c.prepare(&sql)?;
            let params = rusqlite::params_from_iter(args.iter().map(|b| b.as_ref()));
            let mut videos = stmt
                .query_map(params, Video::from_row)?
                .collect::<Result<Vec<_>, _>>()?;
            for v in videos.iter_mut() {
                v.collection_ids = collection_ids_for(c, &v.id)?;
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
            let mut stmt = c.prepare(
                "SELECT c.id, c.name, c.created_at,
                    (SELECT COUNT(*) FROM collection_items ci WHERE ci.collection_id = c.id),
                    (SELECT v.thumbnail_path FROM collection_items ci JOIN videos v ON v.id = ci.video_id
                       WHERE ci.collection_id = c.id ORDER BY ci.added_at ASC LIMIT 1)
                 FROM collections c ORDER BY c.created_at DESC",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(Collection {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        created_at: r.get(2)?,
                        video_count: r.get(3)?,
                        cover_path: r.get(4)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn create_collection(&self, name: &str) -> AppResult<i64> {
        self.with(|c| {
            c.execute(
                "INSERT INTO collections(name, created_at) VALUES (?1, ?2)",
                params![name, now_ms()],
            )?;
            Ok(c.last_insert_rowid())
        })
    }

    pub fn rename_collection(&self, id: i64, name: &str) -> AppResult<()> {
        self.with(|c| {
            c.execute("UPDATE collections SET name = ?2 WHERE id = ?1", params![id, name])?;
            Ok(())
        })
    }

    pub fn delete_collection(&self, id: i64) -> AppResult<()> {
        self.with(|c| {
            c.execute("DELETE FROM collections WHERE id = ?1", [id])?;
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
        }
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

        let cid = db.create_collection("Akhir pekan").unwrap();
        db.set_in_collection(cid, "a", true).unwrap();
        let q = VideoQuery { collection_id: Some(cid), ..Default::default() };
        let res = db.list_videos(&q).unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].collection_ids, vec![cid]);
        assert_eq!(db.list_collections().unwrap()[0].video_count, 1);

        db.delete_video("a").unwrap();
        assert_eq!(db.list_collections().unwrap()[0].video_count, 0);
        assert_eq!(db.list_channels().unwrap(), vec!["Kanal B".to_string()]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
