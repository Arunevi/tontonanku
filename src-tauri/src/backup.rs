//! Cadangkan dan pulihkan pustaka: daftar video, koleksi, favorit, posisi tonton,
//! langganan, dan pengaturan. Berkas videonya sendiri tidak disalin.
//!
//! Cadangan otomatis ditulis ke `<folder video>/.tontonanku/cadangan.json`, jadi ikut
//! selamat bersama videonya saat aplikasi dicopot, dan dikenali lagi setelah dipasang.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::{now_ms, Db, Video, VideoQuery};
use crate::error::{AppError, AppResult};
use crate::library;
use crate::state::AppState;

const APP_TAG: &str = "tontonanku";
const VERSION: u32 = 1;
const DIR: &str = ".tontonanku";
const FILE: &str = "cadangan.json";
const PREVIOUS: &str = "cadangan-sebelumnya.json";
/// Jarak minimum antar cadangan otomatis (posisi tonton berubah terus selama memutar).
const MIN_INTERVAL: Duration = Duration::from_secs(3 * 60);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    app: String,
    version: u32,
    pub created_at: i64,
    #[serde(default)]
    app_version: String,
    #[serde(default)]
    pub device: String,
    /// Pemasangan yang membuat cadangan ini (berganti setelah copot pasang).
    #[serde(default)]
    install_id: String,
    /// Folder video saat cadangan dibuat. Path di `videos` relatif terhadap folder ini.
    #[serde(default)]
    library_dir: String,
    #[serde(default)]
    settings: Option<BackupSettings>,
    #[serde(default)]
    pub videos: Vec<BackupVideo>,
    #[serde(default)]
    pub collections: Vec<BackupCollection>,
    #[serde(default)]
    pub subscriptions: Vec<BackupSubscription>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupSettings {
    default_quality: String,
    max_parallel: u32,
    theme: String,
    autoplay_next: bool,
    /// Kosong di cadangan versi 0.2.13 ke bawah.
    #[serde(default)]
    lan_enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupVideo {
    #[serde(flatten)]
    pub video: Video,
    /// Urutan manual di galeri.
    #[serde(default)]
    order: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupCollection {
    id: i64,
    name: String,
    #[serde(default)]
    parent_id: Option<i64>,
    #[serde(default)]
    created_at: i64,
    #[serde(default)]
    items: Vec<BackupItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupItem {
    video_id: String,
    #[serde(default)]
    added_at: i64,
    #[serde(default)]
    position: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSubscription {
    url: String,
    title: String,
    kind: String,
    quality: String,
    auto_download: bool,
    #[serde(default)]
    created_at: i64,
    #[serde(default)]
    items: Vec<BackupSubscriptionItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupSubscriptionItem {
    video_id: String,
    title: String,
    url: String,
    #[serde(default)]
    duration: Option<f64>,
    status: String,
    #[serde(default)]
    first_seen_at: i64,
}

/// Koleksi yang menunggu video (kolom `collections` di `pending_restore`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PendingItem {
    collection_id: i64,
    added_at: i64,
    position: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    /// Video yang berkasnya ditemukan dan kini ada di galeri.
    pub videos: usize,
    /// Video di cadangan yang berkasnya tidak ada di perangkat ini.
    pub missing: usize,
    pub collections: usize,
    pub subscriptions: usize,
}

/// Cadangan dari pemasangan sebelumnya yang ditemukan di folder video.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundBackup {
    pub created_at: i64,
    pub device: String,
    pub videos: usize,
    /// Video yang berkasnya masih ada di folder itu.
    pub present: usize,
    pub collections: usize,
}

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

// ---------- Path ----------

/// Path relatif (dengan `/`) bila berada di dalam `base`; selain itu apa adanya.
fn to_relative(path: &str, base: &Path) -> String {
    match Path::new(path).strip_prefix(base) {
        Ok(rel) => rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"),
        Err(_) => path.to_string(),
    }
}

/// Mengembalikan path di cadangan ke path di perangkat ini. Path relatif yang mencoba
/// keluar dari folder (`..`) ditolak, karena berkas cadangan bisa berasal dari luar.
fn to_absolute(path: &str, base: &Path) -> Option<PathBuf> {
    let p = Path::new(path);
    if p.is_absolute() {
        return Some(p.to_path_buf());
    }
    // Path absolut dari sistem lain (mis. `C:\...` dibuka di Mac) tidak bisa dipakai.
    if path.is_empty() || path.contains(':') || path.contains('\\') {
        return None;
    }
    let mut out = base.to_path_buf();
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return None;
        }
        out.push(part);
    }
    Some(out)
}

// ---------- Membuat cadangan ----------

fn install_id(db: &Db) -> AppResult<String> {
    if let Some(id) = db.get_setting("install_id")? {
        return Ok(id);
    }
    let id = uuid::Uuid::new_v4().to_string();
    db.set_setting("install_id", &id)?;
    Ok(id)
}

pub fn export(db: &Db, settings: &crate::db::Settings) -> AppResult<Backup> {
    let base = PathBuf::from(&settings.download_dir);
    let mut videos: Vec<BackupVideo> = Vec::new();
    let orders: HashMap<String, Option<i64>> = db.with(|c| {
        let mut stmt = c.prepare("SELECT id, position FROM videos")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        Ok(rows)
    })?;
    for mut v in db.list_videos(&VideoQuery::default())? {
        v.file_path = to_relative(&v.file_path, &base);
        v.thumbnail_path = v.thumbnail_path.map(|t| to_relative(&t, &base));
        for f in v.files.iter_mut() {
            f.file_path = to_relative(&f.file_path, &base);
        }
        for s in v.subtitles.iter_mut() {
            s.path = to_relative(&s.path, &base);
        }
        let order = orders.get(&v.id).copied().flatten();
        videos.push(BackupVideo { video: v, order });
    }
    let (mut collections, subscriptions, pending) = db.with(|c| {
        let mut stmt = c.prepare("SELECT id, name, parent_id, created_at FROM collections ORDER BY id")?;
        let mut collections = stmt
            .query_map([], |r| {
                Ok(BackupCollection { id: r.get(0)?, name: r.get(1)?, parent_id: r.get(2)?, created_at: r.get(3)?, items: vec![] })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut stmt = c.prepare("SELECT video_id, added_at, position FROM collection_items WHERE collection_id = ?1 ORDER BY added_at")?;
        for col in collections.iter_mut() {
            col.items = stmt
                .query_map([col.id], |r| Ok(BackupItem { video_id: r.get(0)?, added_at: r.get(1)?, position: r.get(2)? }))?
                .collect::<Result<_, _>>()?;
        }
        let mut stmt = c.prepare("SELECT id, url, title, kind, quality, auto_download, created_at FROM subscriptions ORDER BY id")?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    BackupSubscription {
                        url: r.get(1)?,
                        title: r.get(2)?,
                        kind: r.get(3)?,
                        quality: r.get(4)?,
                        auto_download: r.get::<_, i64>(5)? != 0,
                        created_at: r.get(6)?,
                        items: vec![],
                    },
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut stmt = c.prepare("SELECT video_id, title, url, duration, status, first_seen_at FROM subscription_items WHERE subscription_id = ?1")?;
        let mut subscriptions = Vec::new();
        for (id, mut sub) in rows {
            sub.items = stmt
                .query_map([id], |r| {
                    Ok(BackupSubscriptionItem {
                        video_id: r.get(0)?,
                        title: r.get(1)?,
                        url: r.get(2)?,
                        duration: r.get(3)?,
                        status: r.get(4)?,
                        first_seen_at: r.get(5)?,
                    })
                })?
                .collect::<Result<_, _>>()?;
            subscriptions.push(sub);
        }
        let mut stmt = c.prepare("SELECT video_id, data, collections FROM pending_restore")?;
        let pending = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok((collections, subscriptions, pending))
    })?;
    // Video yang masih menunggu berkasnya ikut dicadangkan, supaya tidak hilang dari cadangan berikutnya.
    for (id, data, items) in pending {
        let Ok(v) = serde_json::from_str::<BackupVideo>(&data) else { continue };
        videos.push(v);
        for item in serde_json::from_str::<Vec<PendingItem>>(&items).unwrap_or_default() {
            if let Some(col) = collections.iter_mut().find(|c| c.id == item.collection_id) {
                col.items.push(BackupItem { video_id: id.clone(), added_at: item.added_at, position: item.position });
            }
        }
    }
    Ok(Backup {
        app: APP_TAG.into(),
        version: VERSION,
        created_at: now_ms(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        device: settings.device_name.clone(),
        install_id: install_id(db)?,
        library_dir: settings.download_dir.clone(),
        settings: Some(BackupSettings {
            default_quality: settings.default_quality.clone(),
            max_parallel: settings.max_parallel,
            theme: settings.theme.clone(),
            autoplay_next: settings.autoplay_next,
            lan_enabled: Some(settings.lan_enabled),
        }),
        videos,
        collections,
        subscriptions,
    })
}

pub fn read(path: &Path) -> AppResult<Backup> {
    let bad = || AppError::Other("Berkas ini bukan cadangan TontonanKu, atau isinya rusak.".into());
    let text = std::fs::read_to_string(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::InvalidData => bad(),
        _ => AppError::Io(e),
    })?;
    let b: Backup = serde_json::from_str(&text).map_err(|_| bad())?;
    if b.app != APP_TAG {
        return Err(bad());
    }
    if b.version > VERSION {
        return Err(AppError::Other("Cadangan ini dibuat TontonanKu yang lebih baru. Perbarui aplikasinya dulu.".into()));
    }
    Ok(b)
}

/// Menulis lewat berkas sementara, supaya cadangan lama tidak rusak bila terputus di tengah.
fn write(path: &Path, b: &Backup) -> AppResult<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(b).map_err(|e| AppError::Other(e.to_string()))?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

// ---------- Memulihkan ----------

/// Memasang favorit, posisi, urutan, dan koleksi video yang menunggu di `pending_restore`.
/// Dipanggil setiap video masuk ke pustaka.
pub fn apply_pending(c: &Connection, video_id: &str) -> AppResult<()> {
    let row: Option<(String, String)> = c
        .query_row("SELECT data, collections FROM pending_restore WHERE video_id = ?1", [video_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    let Some((data, items)) = row else { return Ok(()) };
    if let Ok(v) = serde_json::from_str::<BackupVideo>(&data) {
        apply_state(c, video_id, &v)?;
    }
    for item in serde_json::from_str::<Vec<PendingItem>>(&items).unwrap_or_default() {
        add_item(c, item.collection_id, video_id, item.added_at, item.position)?;
    }
    c.execute("DELETE FROM pending_restore WHERE video_id = ?1", [video_id])?;
    Ok(())
}

/// Favorit digabung; posisi tonton memakai yang terakhir diputar.
fn apply_state(c: &Connection, id: &str, v: &BackupVideo) -> AppResult<()> {
    c.execute(
        "UPDATE videos SET favorite = MAX(favorite, ?2), position = COALESCE(position, ?3) WHERE id = ?1",
        params![id, v.video.favorite as i64, v.order],
    )?;
    if let Some(played) = v.video.last_played_at {
        c.execute(
            "UPDATE videos SET last_position = ?2, last_played_at = ?3 WHERE id = ?1 AND COALESCE(last_played_at, 0) < ?3",
            params![id, v.video.last_position, played],
        )?;
    }
    Ok(())
}

fn add_item(c: &Connection, collection_id: i64, video_id: &str, added_at: i64, position: Option<i64>) -> AppResult<()> {
    // Koleksinya bisa saja sudah dihapus selama video menunggu.
    c.execute(
        "INSERT OR IGNORE INTO collection_items(collection_id, video_id, added_at, position)
         SELECT id, ?2, ?3, ?4 FROM collections WHERE id = ?1",
        params![collection_id, video_id, added_at, position],
    )?;
    Ok(())
}

/// Menggabungkan cadangan ke pustaka. `base` = folder tempat path relatif dicari.
/// Yang sudah ada di pustaka tidak pernah dihapus.
pub fn restore(db: &Db, b: &Backup, base: &Path) -> AppResult<RestoreResult> {
    let mut result = RestoreResult::default();

    // Koleksi: nama dan induk yang sama dianggap koleksi yang sama.
    let mut ids: HashMap<i64, i64> = HashMap::new();
    let mut waiting: Vec<&BackupCollection> = b.collections.iter().collect();
    while !waiting.is_empty() {
        let (ready, rest): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|c| {
            c.parent_id.map(|p| ids.contains_key(&p) || !b.collections.iter().any(|x| x.id == p)).unwrap_or(true)
        });
        if ready.is_empty() {
            break; // Induk yang melingkar: cadangan rusak, sisanya dilewati.
        }
        for col in ready {
            let parent = col.parent_id.and_then(|p| ids.get(&p).copied());
            let id = db.with(|c| {
                let found: Option<i64> = c
                    .query_row("SELECT id FROM collections WHERE name = ?1 AND parent_id IS ?2 ORDER BY id LIMIT 1", params![col.name, parent], |r| r.get(0))
                    .optional()?;
                if let Some(id) = found {
                    return Ok(id);
                }
                c.execute("INSERT INTO collections(name, created_at, parent_id) VALUES (?1, ?2, ?3)", params![col.name, col.created_at, parent])?;
                Ok(c.last_insert_rowid())
            })?;
            ids.insert(col.id, id);
            result.collections += 1;
        }
        waiting = rest;
    }
    let mut items: HashMap<&str, Vec<PendingItem>> = HashMap::new();
    for col in &b.collections {
        let Some(&collection_id) = ids.get(&col.id) else { continue };
        for i in &col.items {
            items.entry(&i.video_id).or_default().push(PendingItem { collection_id, added_at: i.added_at, position: i.position });
        }
    }

    for bv in &b.videos {
        let id = &bv.video.id;
        // Ditulis dulu sebagai "menunggu"; begitu videonya ada, `apply_pending` memasangnya.
        db.with(|c| {
            c.execute(
                "INSERT INTO pending_restore(video_id, data, collections) VALUES (?1, ?2, ?3)
                 ON CONFLICT(video_id) DO UPDATE SET data = excluded.data, collections = excluded.collections",
                params![
                    id,
                    serde_json::to_string(bv).map_err(|e| AppError::Other(e.to_string()))?,
                    serde_json::to_string(items.get(id.as_str()).map(Vec::as_slice).unwrap_or(&[])).unwrap_or_else(|_| "[]".into())
                ],
            )?;
            Ok(())
        })?;
        if db.video_exists(id)? {
            db.with(|c| apply_pending(c, id))?;
            result.videos += 1;
        } else if let Some(v) = locate(&bv.video, base) {
            db.upsert_video(&v)?;
            result.videos += 1;
        } else {
            result.missing += 1;
        }
    }

    for sub in &b.subscriptions {
        if db.subscription_by_url(&sub.url)?.is_some() {
            continue;
        }
        db.with(|c| {
            c.execute(
                "INSERT INTO subscriptions(url, title, kind, quality, auto_download, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![sub.url, sub.title, sub.kind, sub.quality, sub.auto_download as i64, sub.created_at],
            )?;
            let sid = c.last_insert_rowid();
            for i in &sub.items {
                c.execute(
                    "INSERT OR IGNORE INTO subscription_items(subscription_id, video_id, title, url, duration, status, first_seen_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![sid, i.video_id, i.title, i.url, i.duration, i.status, i.first_seen_at],
                )?;
            }
            Ok(())
        })?;
        result.subscriptions += 1;
    }
    Ok(result)
}

/// Video dengan path di perangkat ini, bila minimal satu berkasnya masih ada.
fn locate(v: &Video, base: &Path) -> Option<Video> {
    let find = |p: &str| to_absolute(p, base).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned());
    let mut out = v.clone();
    out.files = v
        .files
        .iter()
        .filter_map(|f| {
            let mut f = f.clone();
            f.file_path = find(&f.file_path)?;
            Some(f)
        })
        .collect();
    if out.files.is_empty() {
        return None;
    }
    let primary = find(&v.file_path)
        .and_then(|p| out.files.iter().find(|f| f.file_path == p))
        .unwrap_or(&out.files[0])
        .clone();
    out.file_path = primary.file_path;
    out.width = primary.width.or(v.width);
    out.height = primary.height;
    out.filesize = primary.filesize;
    out.audio_only = primary.label == "audio";
    out.thumbnail_path = v.thumbnail_path.as_deref().and_then(find);
    out.subtitles = v
        .subtitles
        .iter()
        .filter_map(|s| Some(crate::db::Subtitle { lang: s.lang.clone(), path: find(&s.path)? }))
        .collect();
    Some(out)
}

// ---------- Cadangan otomatis ----------

fn auto_path(dir: &str) -> PathBuf {
    Path::new(dir).join(DIR).join(FILE)
}

/// Cadangan milik pemasangan lain yang belum dijawab pengguna (pulihkan atau abaikan).
fn unanswered(db: &Db, path: &Path) -> Option<Backup> {
    let b = read(path).ok()?;
    (b.install_id != install_id(db).ok()?).then_some(b)
}

struct AutoState {
    changes: i64,
    at: Option<Instant>,
}

static AUTO: Mutex<AutoState> = Mutex::new(AutoState { changes: -1, at: None });

/// Menulis cadangan otomatis bila pustaka berubah. `force` melewati jarak minimum
/// (dipakai saat aplikasi ditutup atau disembunyikan).
pub fn auto_save(app: &AppHandle, force: bool) -> AppResult<bool> {
    let st = state(app);
    let mut auto = AUTO.lock().unwrap_or_else(|p| p.into_inner());
    if !force && auto.at.map(|t| t.elapsed() < MIN_INTERVAL).unwrap_or(false) {
        return Ok(false);
    }
    let changes = st.db.with(|c| Ok(c.query_row("SELECT total_changes()", [], |r| r.get::<_, i64>(0))?))?;
    if changes == auto.changes {
        return Ok(false);
    }
    if !save_to_library(&st.db, &st.settings())? {
        return Ok(false);
    }
    auto.changes = st.db.with(|c| Ok(c.query_row("SELECT total_changes()", [], |r| r.get::<_, i64>(0))?))?;
    auto.at = Some(Instant::now());
    Ok(true)
}

/// Menulis cadangan ke folder video. Tidak pernah menimpa cadangan pemasangan lain yang
/// belum dijawab, dan tidak menulis pustaka yang masih kosong.
fn save_to_library(db: &Db, settings: &crate::db::Settings) -> AppResult<bool> {
    let path = auto_path(&settings.download_dir);
    let b = export(db, settings)?;
    if (b.videos.is_empty() && b.collections.is_empty() && b.subscriptions.is_empty()) || unanswered(db, &path).is_some() {
        return Ok(false);
    }
    // Simpan satu cadangan yang lebih lama (diganti paling sering sekali sehari).
    let previous = path.with_file_name(PREVIOUS);
    let day = Duration::from_secs(24 * 60 * 60);
    let stale = std::fs::metadata(&previous)
        .and_then(|m| m.modified())
        .map(|t| t.elapsed().map(|e| e > day).unwrap_or(false))
        .unwrap_or(true);
    if stale && path.is_file() {
        let _ = std::fs::copy(&path, &previous);
    }
    write(&path, &b)?;
    Ok(true)
}

pub fn start_worker(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let a = app.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                if let Err(e) = auto_save(&a, false) {
                    log::warn!("cadangan otomatis gagal: {e}");
                }
            })
            .await;
        }
    });
}

/// Cadangan dari pemasangan sebelumnya di folder video, bila ada dan belum dijawab.
pub fn found(app: &AppHandle) -> Option<FoundBackup> {
    let st = state(app);
    let dir = st.settings().download_dir;
    let b = unanswered(&st.db, &auto_path(&dir))?;
    if b.videos.is_empty() && b.collections.is_empty() && b.subscriptions.is_empty() {
        return None;
    }
    let base = Path::new(&dir);
    Some(FoundBackup {
        created_at: b.created_at,
        device: b.device.clone(),
        videos: b.videos.len(),
        present: b.videos.iter().filter(|v| locate(&v.video, base).is_some()).count(),
        collections: b.collections.len(),
    })
}

fn finish(app: &AppHandle) {
    if let Ok(videos) = state(app).db.list_videos(&VideoQuery::default()) {
        library::allow_all(app, &videos);
    }
    // Thumbnail yang tidak ikut selamat dibuat lagi di latar.
    crate::media::kick();
    let _ = app.emit(library::EVENT_LIBRARY_CHANGED, "pulih");
    let _ = app.emit(crate::subscriptions::EVENT_SUBSCRIPTIONS, ());
}

fn restore_settings(app: &AppHandle, b: &Backup) -> AppResult<()> {
    let Some(old) = &b.settings else { return Ok(()) };
    let st = state(app);
    let mut s = st.settings();
    s.default_quality = crate::downloader::Quality::parse(&old.default_quality).label();
    s.max_parallel = old.max_parallel.clamp(1, 6);
    if matches!(old.theme.as_str(), "dark" | "light") {
        s.theme = old.theme.clone();
    }
    s.autoplay_next = old.autoplay_next;
    // Tanpa ini berbagi mati diam-diam setelah pasang ulang, dan perangkat lain tidak menemukannya.
    s.lan_enabled |= old.lan_enabled.unwrap_or(false);
    st.db.save_settings(&s)?;
    st.set_settings(s.clone());
    crate::lan::apply(app, s.lan_enabled, &s.device_name);
    Ok(())
}

/// Memulihkan cadangan yang ditemukan di folder video.
pub fn restore_found(app: &AppHandle) -> AppResult<RestoreResult> {
    let st = state(app);
    let dir = st.settings().download_dir;
    let path = auto_path(&dir);
    let b = read(&path)?;
    let result = restore(&st.db, &b, Path::new(&dir))?;
    restore_settings(app, &b)?;
    // Sudah digabung: cadangan lama disimpan sebagai arsip, lalu cadangan baru mengambil tempatnya.
    archive(&path, b.created_at)?;
    finish(app);
    auto_save(app, true)?;
    Ok(result)
}

fn archive(path: &Path, created_at: i64) -> AppResult<()> {
    std::fs::rename(path, path.with_file_name(format!("cadangan-{created_at}.json")))?;
    Ok(())
}

/// Tidak dipulihkan: cadangan lama tetap disimpan dengan nama lain.
pub fn dismiss_found(app: &AppHandle) -> AppResult<()> {
    let st = state(app);
    let path = auto_path(&st.settings().download_dir);
    match unanswered(&st.db, &path) {
        Some(b) => archive(&path, b.created_at),
        None => Ok(()),
    }
}

/// Menulis cadangan ke berkas pilihan pengguna.
pub fn export_to(app: &AppHandle, path: &Path) -> AppResult<()> {
    let st = state(app);
    write(path, &export(&st.db, &st.settings())?)
}

/// Memulihkan dari berkas pilihan pengguna.
pub fn restore_from(app: &AppHandle, path: &Path) -> AppResult<RestoreResult> {
    let st = state(app);
    let b = read(path)?;
    // Folder lama dipakai bila masih ada di perangkat ini; selain itu folder video sekarang.
    let old = Path::new(&b.library_dir);
    let base = if old.is_absolute() && old.is_dir() { old.to_path_buf() } else { PathBuf::from(st.settings().download_dir) };
    let result = restore(&st.db, &b, &base)?;
    finish(app);
    Ok(result)
}

// ---------- Video yang belum ada ----------

fn missing(db: &Db) -> AppResult<Vec<BackupVideo>> {
    db.with(|c| {
        let mut stmt = c.prepare("SELECT data FROM pending_restore")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows.iter().filter_map(|d| serde_json::from_str(d).ok()).collect())
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingInfo {
    pub total: usize,
    /// Yang alamat sumbernya masih diketahui, jadi bisa diunduh lagi.
    pub downloadable: usize,
}

fn downloadable(v: &BackupVideo) -> bool {
    crate::downloader::ytdlp::validate_url(&v.video.source_url).is_ok()
}

pub fn missing_info(app: &AppHandle) -> AppResult<MissingInfo> {
    let list = missing(&state(app).db)?;
    Ok(MissingInfo { total: list.len(), downloadable: list.iter().filter(|v| downloadable(v)).count() })
}

/// Mengunduh lagi video cadangan yang berkasnya tidak ada, dengan kualitas semula.
pub fn download_missing(app: &AppHandle) -> AppResult<usize> {
    use crate::downloader::{enqueue, ytdlp::Entry, Quality};
    let mut count = 0;
    for v in missing(&state(app).db)?.into_iter().filter(downloadable) {
        let quality = v.video.files.first().map(|f| Quality::parse(&f.label)).unwrap_or(Quality::Best);
        let entry = Entry {
            id: v.video.id.clone(),
            title: v.video.title.clone(),
            url: v.video.source_url.clone(),
            duration: Some(v.video.duration),
            playlist_title: None,
            heights: vec![],
        };
        count += enqueue(app, vec![entry], vec![quality])?.added.len();
    }
    Ok(count)
}

pub fn forget_missing(app: &AppHandle) -> AppResult<()> {
    state(app).db.with(|c| {
        c.execute("DELETE FROM pending_restore", [])?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::VideoFile;

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tmp() -> Tmp {
        let d = std::env::temp_dir().join(format!("ttk-backup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        Tmp(d)
    }

    fn video(dir: &Path, id: &str) -> Video {
        let file = dir.join("Kanal").join(format!("Judul {id}.mp4"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"video").unwrap();
        let path = file.to_string_lossy().into_owned();
        serde_json::from_value(serde_json::json!({
            "id": id, "sourceUrl": format!("https://www.youtube.com/watch?v={id}"), "title": format!("Judul {id}"),
            "channel": "Kanal", "channelId": "", "description": "", "duration": 60.0, "width": 1280, "height": 720,
            "filesize": 5, "filePath": path, "thumbnailPath": null, "subtitles": [], "audioOnly": false,
            "uploadDate": null, "downloadedAt": 1, "lastPosition": 0.0, "lastPlayedAt": null, "favorite": false,
            "files": [VideoFile { label: "720p".into(), width: Some(1280), height: Some(720), file_path: path.clone(), filesize: 5, vcodec: None, acodec: None, fps: None, created_at: 1 }],
        }))
        .unwrap()
    }

    fn settings(db: &Db, dir: &Path) -> crate::db::Settings {
        db.load_settings(&dir.to_string_lossy()).unwrap()
    }

    /// Skenario copot pasang: pustaka lama dicadangkan otomatis, database hilang, folder video selamat.
    #[test]
    fn survives_reinstall() {
        let t = tmp();
        let lib = t.0.join("Movies/TontonanKu");
        let old = Db::open(&t.0.join("lama.db")).unwrap();
        for id in ["a", "b", "c"] {
            old.upsert_video(&video(&lib, id)).unwrap();
        }
        let music = old.create_collection("Musik", None).unwrap();
        let band = old.create_collection("Band", Some(music)).unwrap();
        old.set_in_collection(band, "a", true).unwrap();
        old.set_in_collection(band, "c", true).unwrap();
        old.set_favorite("b", true).unwrap();
        old.save_position("a", 42.0).unwrap();
        old.reorder_videos(&["c".into(), "a".into(), "b".into()]).unwrap();
        let sub = old.create_subscription("https://www.youtube.com/@x/videos", "X", "channel", "720p", true).unwrap();
        old.add_subscription_item(sub, "z", "Z", "https://youtu.be/z", None, "skipped").unwrap();
        assert!(save_to_library(&old, &settings(&old, &lib)).unwrap());

        // Pasang ulang; video "c" ikut hilang.
        std::fs::remove_file(lib.join("Kanal/Judul c.mp4")).unwrap();
        let new = Db::open(&t.0.join("baru.db")).unwrap();
        let s = settings(&new, &lib);
        let path = auto_path(&s.download_dir);
        // Pustaka baru tidak boleh menimpa cadangan lama sebelum dijawab.
        new.create_collection("Baru", None).unwrap();
        assert!(!save_to_library(&new, &s).unwrap());
        let b = unanswered(&new, &path).expect("cadangan lama ditemukan");
        assert!(b.videos.iter().all(|v| v.video.file_path.starts_with("Kanal/")));

        let r = restore(&new, &b, &lib).unwrap();
        assert_eq!(r, RestoreResult { videos: 2, missing: 1, collections: 2, subscriptions: 1 });
        let a = new.get_video("a").unwrap();
        assert_eq!(a.last_position, 42.0);
        assert!(Path::new(&a.file_path).is_file());
        assert!(new.get_video("b").unwrap().favorite);
        let cols = new.list_collections().unwrap();
        let band = cols.iter().find(|c| c.name == "Band").unwrap();
        assert_eq!(cols.iter().find(|c| Some(c.id) == band.parent_id).unwrap().name, "Musik");
        assert_eq!(a.collection_ids, vec![band.id]);
        assert!(new.subscription_known_ids(1).unwrap().contains("z"));

        // Video yang hilang tetap ada di cadangan berikutnya, dan keterangannya kembali saat diunduh lagi.
        archive(&path, b.created_at).unwrap();
        assert!(save_to_library(&new, &s).unwrap());
        let again = read(&path).unwrap();
        assert_eq!(again.videos.len(), 3);
        assert!(again.collections.iter().any(|c| c.name == "Band" && c.items.len() == 2));
        assert_eq!(missing(&new).unwrap().len(), 1);
        new.upsert_video(&video(&lib, "c")).unwrap();
        assert_eq!(new.get_video("c").unwrap().collection_ids, vec![band.id]);
        assert!(missing(&new).unwrap().is_empty());
        let order: Vec<String> = new
            .list_videos(&VideoQuery { sort: crate::db::SortBy::Manual, ..Default::default() })
            .unwrap()
            .into_iter()
            .map(|v| v.id)
            .collect();
        assert_eq!(order, ["c", "a", "b"]);

        // Memulihkan dua kali tidak menggandakan apa pun.
        restore(&new, &again, &lib).unwrap();
        assert_eq!(new.list_collections().unwrap().len(), 3);
        assert_eq!(new.list_videos(&VideoQuery::default()).unwrap().len(), 3);
    }

    #[test]
    fn keeps_newer_position_and_rejects_bad_paths() {
        let t = tmp();
        let db = Db::open(&t.0.join("x.db")).unwrap();
        db.upsert_video(&video(&t.0, "a")).unwrap();
        db.save_position("a", 10.0).unwrap();
        let s = settings(&db, &t.0);
        let b = export(&db, &s).unwrap();
        db.save_position("a", 99.0).unwrap();
        db.with(|c| Ok(c.execute("UPDATE videos SET last_played_at = last_played_at + 1000", []).map(|_| ())?)).unwrap();
        restore(&db, &b, &t.0).unwrap();
        assert_eq!(db.get_video("a").unwrap().last_position, 99.0);

        assert_eq!(to_absolute("a/b.mp4", Path::new("/x")), Some(PathBuf::from("/x/a/b.mp4")));
        assert_eq!(to_absolute("../rahasia", Path::new("/x")), None);
        assert_eq!(to_absolute("a/../../b", Path::new("/x")), None);
        #[cfg(unix)]
        assert_eq!(to_absolute("C:\\Video\\a.mp4", Path::new("/x")), None);

        std::fs::write(t.0.join("bukan.json"), "{\"halo\": 1}").unwrap();
        assert!(read(&t.0.join("bukan.json")).is_err());
    }
}
