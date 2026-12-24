//! Mengelola pustaka: ganti nama video, impor berkas dari komputer, dan ringkasan
//! penyimpanan (ruang disk, ukuran tiap video, berkas yatim di folder unduhan).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::db::{now_ms, Subtitle, Video, VideoFile, VideoQuery};
use crate::error::{AppError, AppResult};
use crate::library;
use crate::state::AppState;

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

// ---------- Ganti nama ----------

/// Nama berkas yang aman di Windows dan macOS.
pub fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches(|c: char| c == '.' || c == ' ');
    // Batasi panjang dalam byte (sistem berkas umumnya 255 byte per nama).
    let mut out = String::new();
    for c in trimmed.chars() {
        if out.len() + c.len_utf8() > 150 {
            break;
        }
        out.push(c);
    }
    if out.is_empty() {
        "Video".into()
    } else {
        out
    }
}

/// Bagian nama berkas (tanpa folder dan ekstensi) dari berkas utama.
fn base_name(file: &Path) -> String {
    file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Nama dasar baru: judul baru, dengan penanda ` [id]` dipertahankan bila ada.
fn new_base(old_base: &str, title: &str, id: &str) -> String {
    let tag = format!(" [{id}]");
    if old_base.ends_with(&tag) {
        format!("{}{tag}", safe_file_name(title))
    } else {
        safe_file_name(title)
    }
}

/// Semua berkas milik video yang namanya diawali nama dasar berkas utama.
pub(crate) fn related_files(video: &Video) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = vec![PathBuf::from(&video.file_path)];
    paths.extend(video.files.iter().map(|f| PathBuf::from(&f.file_path)));
    if let Some(t) = &video.thumbnail_path {
        paths.push(PathBuf::from(t));
    }
    paths.extend(video.subtitles.iter().map(|s| PathBuf::from(&s.path)));
    paths.push(crate::downloader::ytdlp::info_path(Path::new(&video.file_path)));
    let mut seen = HashSet::new();
    paths.retain(|p| p.exists() && seen.insert(p.clone()));
    paths
}

/// Rencana ganti nama: pasangan (lama, baru) untuk berkas yang diawali nama dasar lama.
pub fn rename_plan(video: &Video, title: &str) -> Vec<(PathBuf, PathBuf)> {
    let primary = Path::new(&video.file_path);
    let old = base_name(primary);
    let new = new_base(&old, title, &video.id);
    if old.is_empty() || old == new {
        return Vec::new();
    }
    related_files(video)
        .into_iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            let rest = name.strip_prefix(&old)?;
            Some((p.clone(), p.with_file_name(format!("{new}{rest}"))))
        })
        .collect()
}

/// Mengganti judul video. Bila `rename_files`, berkas di disk ikut diganti nama.
pub fn rename_video(app: &AppHandle, id: &str, title: &str, rename_files: bool) -> AppResult<Video> {
    let title: String = title.trim().chars().take(300).collect();
    if title.is_empty() {
        return Err(AppError::Other("Nama video tidak boleh kosong.".into()));
    }
    let st = state(app);
    let video = st.db.get_video(id)?;
    if rename_files {
        let busy = st.downloads.list().into_iter().any(|j| {
            j.video_id == id
                && matches!(
                    j.status,
                    crate::downloader::JobStatus::Queued | crate::downloader::JobStatus::Paused | crate::downloader::JobStatus::Running | crate::downloader::JobStatus::Processing
                )
        });
        if busy {
            return Err(AppError::Other("Video ini sedang diunduh. Tunggu sampai selesai, lalu ganti nama berkasnya.".into()));
        }
        let plan = rename_plan(&video, &title);
        for (_, to) in &plan {
            // Di macOS/Windows nama yang hanya beda huruf besar-kecil adalah berkas yang sama.
            let same = plan.iter().any(|(from, _)| from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase());
            if to.exists() && !same {
                return Err(AppError::Other(format!(
                    "Sudah ada berkas bernama \"{}\" di folder itu. Pilih nama lain.",
                    to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
                )));
            }
        }
        let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
        for (from, to) in &plan {
            if let Err(e) = std::fs::rename(from, to) {
                // Kembalikan yang sudah terlanjur diganti.
                for (a, b) in done.iter().rev() {
                    let _ = std::fs::rename(b, a);
                }
                return Err(AppError::Other(format!("Berkas tidak bisa diganti nama ({e}). Mungkin sedang dibuka aplikasi lain.")));
            }
            done.push((from.clone(), to.clone()));
        }
        let map: Vec<(String, String)> = done
            .iter()
            .map(|(a, b)| (a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned()))
            .collect();
        if let Err(e) = st.db.replace_paths(id, &map) {
            for (a, b) in done.iter().rev() {
                let _ = std::fs::rename(b, a);
            }
            return Err(e);
        }
    }
    st.db.set_title(id, &title)?;
    let _ = app.emit(library::EVENT_LIBRARY_CHANGED, id);
    st.db.get_video(id)
}

// ---------- Impor ----------

pub const EVENT_IMPORT: &str = "import://progress";

pub const MEDIA_EXTS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "flv", "mpg", "mpeg", "ts", "m2ts", "mts", "vob", "3gp", "ogv", "mp3", "m4a", "aac", "wav",
    "flac", "ogg", "opus", "wma",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgress {
    pub index: usize,
    pub count: usize,
    pub name: String,
    pub stage: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub added: Vec<String>,
    /// Nama berkas yang dilewati, beserta alasannya.
    pub skipped: Vec<String>,
}

/// ID stabil untuk berkas impor: nama + ukuran, supaya berkas yang sama tidak masuk dua kali.
pub fn import_id(name: &str, size: u64) -> String {
    // FNV-1a 64-bit.
    let mut h: u64 = 0xcbf29ce484222325;
    for b in name.to_lowercase().bytes().chain(size.to_le_bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("lokal-{h:016x}")
}

fn tool_cmd(app: &AppHandle, tool: crate::tools::Tool) -> AppResult<tauri_plugin_shell::process::Command> {
    if crate::tools::path(tool).is_none() {
        return Err(AppError::Other("Alat pembaca video (ffmpeg) belum siap. Tunggu sampai penyiapan alat selesai, lalu coba lagi.".into()));
    }
    crate::tools::command(app, tool)
}

/// Salin berkas tanpa menimpa: nama diberi akhiran (2), (3), … bila sudah ada.
fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

async fn import_one(app: &AppHandle, src: &Path, copy: bool, extras_dir: &Path, emit: &(dyn Fn(&str) + Sync)) -> AppResult<String> {
    let st = state(app);
    let meta = std::fs::metadata(src).map_err(|_| AppError::NotFound("berkas".into()))?;
    if !meta.is_file() {
        return Err(AppError::Other("bukan berkas".into()));
    }
    let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !MEDIA_EXTS.contains(&ext.as_str()) {
        return Err(AppError::Other("bukan berkas video atau audio".into()));
    }
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let id = import_id(&name, meta.len());
    if st.db.video_exists(&id)? {
        return Err(AppError::Other("sudah ada di galeri".into()));
    }

    // Baca detail dulu: berkas yang tidak bisa dibaca ffprobe tidak disalin.
    emit("Membaca detail");
    let probe_out = tool_cmd(app, crate::tools::Tool::Ffprobe)?
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(src.to_string_lossy().to_string())
        .output()
        .await?;
    let probe: serde_json::Value = serde_json::from_slice(&probe_out.stdout).unwrap_or(serde_json::Value::Null);
    if probe.get("streams").and_then(|s| s.as_array()).map(|a| a.is_empty()).unwrap_or(true) {
        return Err(AppError::Other("berkas tidak bisa dibaca sebagai video atau audio".into()));
    }
    let mut fi = library::FileInspection::default();
    library::apply_probe(&mut fi, &probe);

    // MKV, AVI, dan sejenisnya tidak bisa diputar WebView: diubah ke MP4 di
    // <folder unduhan>/Impor. Berkas aslinya tidak diubah atau dihapus.
    let mut embedded_subs: Vec<Subtitle> = Vec::new();
    let mut converted_codecs: Option<(Option<String>, Option<String>)> = None;
    let convert = crate::media::needs_conversion(src);
    let file = if convert {
        let dir = PathBuf::from(st.settings().download_dir).join("Impor");
        std::fs::create_dir_all(&dir)?;
        if let Ok(free) = fs4::available_space(&dir) {
            if free < meta.len() + 200 * 1024 * 1024 {
                return Err(AppError::DiskFull("Ruang penyimpanan tidak cukup untuk mengubah berkas ini ke MP4.".into()));
            }
        }
        let audio_only = fi.video.is_none();
        let target = crate::media::converted_name(Path::new(&name), audio_only);
        let target_name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let dest = unique_dest(&dir, &target_name);
        let base = base_name(&dest);
        let ext = src.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
        let progress = |pct: f64, encodes: bool| {
            if encodes {
                emit(&format!("Mengubah {ext} ke MP4 ({pct:.0}%)"));
            } else {
                emit(&format!("Membungkus ulang {ext} ke MP4 ({pct:.0}%)"));
            }
        };
        let c = crate::media::convert(app, src, &dest, &dir, &base, &progress).await?;
        for sub in &c.subtitles {
            library::allow_path(app, Path::new(&sub.path));
        }
        embedded_subs = c.subtitles;
        converted_codecs = Some((c.vcodec, c.acodec));
        dest
    } else if copy {
        emit("Menyalin ke folder TontonanKu");
        let dir = PathBuf::from(st.settings().download_dir).join("Impor");
        std::fs::create_dir_all(&dir)?;
        if let Ok(free) = fs4::available_space(&dir) {
            if free < meta.len() + 200 * 1024 * 1024 {
                return Err(AppError::DiskFull("Ruang penyimpanan tidak cukup untuk menyalin berkas ini.".into()));
            }
        }
        let dest = unique_dest(&dir, &name);
        let (s, d) = (src.to_path_buf(), dest.clone());
        tauri::async_runtime::spawn_blocking(move || std::fs::copy(&s, &d))
            .await
            .map_err(|e| AppError::Other(e.to_string()))??;
        dest
    } else {
        src.to_path_buf()
    };
    library::allow_path(app, &file);

    let audio_only = fi.video.is_none();
    let duration = fi.duration.unwrap_or(0.0);
    let stem = base_name(&file);

    // Thumbnail: bingkai di sekitar 10% durasi. Disimpan di samping berkas bila disalin,
    // atau di folder data aplikasi bila berkas aslinya dibiarkan di tempatnya.
    // Berkas ada di folder TontonanKu (disalin atau hasil ubah ke MP4).
    let ours = copy || convert;
    let thumb_path = if ours { file.with_extension("jpg") } else { extras_dir.join(format!("{id}.jpg")) };
    let mut thumbnail = None;
    // Audio: sampul album yang tertanam, bila ada.
    emit("Membuat thumbnail");
    if crate::media::make_thumbnail(app, &file, &thumb_path, duration, audio_only).await {
        thumbnail = Some(thumb_path.to_string_lossy().into_owned());
    }

    // Subtitle di samping berkas asli: .vtt dipakai langsung, .srt diubah ke .vtt.
    let mut subtitles = embedded_subs;
    if let Some(dir) = src.parent() {
        let src_stem = base_name(src);
        if let Ok(rd) = std::fs::read_dir(dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                let fname = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let Some(rest) = fname.strip_prefix(&src_stem) else { continue };
                let lower = rest.to_lowercase();
                if !(lower.ends_with(".vtt") || lower.ends_with(".srt")) {
                    continue;
                }
                // "film.id.srt" -> "id"; "film.srt" -> "und"
                let lang = rest.trim_start_matches('.').rsplit_once('.').map(|(l, _)| l).filter(|l| !l.is_empty()).unwrap_or("und");
                let lang: String = lang.chars().filter(|c| c.is_alphanumeric() || *c == '-').take(12).collect();
                let lang = if lang.is_empty() { "und".to_string() } else { lang };
                let out_dir = if ours { file.parent().unwrap_or(extras_dir).to_path_buf() } else { extras_dir.to_path_buf() };
                let base = if ours { stem.clone() } else { id.clone() };
                let out = out_dir.join(format!("{base}.{lang}.vtt"));
                let ok = if lower.ends_with(".vtt") {
                    std::fs::copy(&p, &out).is_ok()
                } else {
                    tool_cmd(app, crate::tools::Tool::Ffmpeg)?
                        .args(["-v", "error", "-y", "-i"])
                        .arg(p.to_string_lossy().to_string())
                        .arg(out.to_string_lossy().to_string())
                        .output()
                        .await
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                };
                if ok && out.exists() {
                    library::allow_path(app, &out);
                    subtitles.retain(|s: &Subtitle| s.lang != lang);
                    subtitles.push(Subtitle { lang, path: out.to_string_lossy().into_owned() });
                }
            }
        }
    }

    let (width, height) = fi.video.as_ref().map(|v| (v.width, v.height)).unwrap_or((None, None));
    let filesize = std::fs::metadata(&file).map(|m| m.len() as i64).unwrap_or(meta.len() as i64);
    let primary = VideoFile {
        label: VideoFile::label_for(height, audio_only),
        width,
        height,
        file_path: file.to_string_lossy().into_owned(),
        filesize,
        vcodec: match &converted_codecs {
            Some((v, _)) => v.clone(),
            None => fi.video.as_ref().and_then(|v| v.codec.clone()),
        },
        acodec: match &converted_codecs {
            Some((_, a)) => a.clone(),
            None => fi.audio.as_ref().and_then(|a| a.codec.clone()),
        },
        fps: fi.video.as_ref().and_then(|v| v.fps),
        created_at: now_ms(),
    };
    let title = Path::new(&name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or(name.clone());
    let video = Video {
        id: id.clone(),
        source_url: String::new(),
        title,
        channel: String::new(),
        channel_id: String::new(),
        description: String::new(),
        duration,
        width,
        height,
        filesize,
        file_path: file.to_string_lossy().into_owned(),
        thumbnail_path: thumbnail,
        subtitles,
        audio_only,
        upload_date: None,
        downloaded_at: now_ms(),
        last_position: 0.0,
        last_played_at: None,
        favorite: false,
        collection_ids: vec![],
        files: vec![primary],
        available_heights: vec![],
    };
    st.db.upsert_video(&video)?;
    Ok(id)
}

/// Mengimpor berkas video/audio dari komputer ke galeri.
/// `copy`: salin ke `<folder unduhan>/Impor`; bila tidak, berkas dibiarkan di tempatnya.
pub async fn import_files(app: &AppHandle, paths: Vec<String>, copy: bool) -> AppResult<ImportResult> {
    let extras_dir = app.path().app_data_dir()?.join("impor");
    std::fs::create_dir_all(&extras_dir)?;
    library::allow_dir(app, &extras_dir);
    let mut result = ImportResult::default();
    let count = paths.len();
    for (i, raw) in paths.iter().enumerate() {
        let src = PathBuf::from(raw);
        let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| raw.clone());
        let emit = |stage: &str| {
            let _ = app.emit(EVENT_IMPORT, ImportProgress { index: i + 1, count, name: name.clone(), stage: stage.into() });
        };
        match import_one(app, &src, copy, &extras_dir, &emit).await {
            Ok(id) => {
                result.added.push(id);
                let _ = app.emit(library::EVENT_LIBRARY_CHANGED, &result.added.last());
            }
            Err(e) => result.skipped.push(format!("{name}: {}", e)),
        }
    }
    let _ = app.emit(EVENT_IMPORT, ImportProgress { index: count, count, name: String::new(), stage: "Selesai".into() });
    Ok(result)
}

// ---------- Penyimpanan ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageFile {
    pub label: String,
    pub path: String,
    pub size: i64,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageVideo {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub thumbnail_path: Option<String>,
    pub duration: f64,
    pub downloaded_at: i64,
    pub last_played_at: Option<i64>,
    /// Bagian yang sudah ditonton (0..1).
    pub watched: f64,
    pub favorite: bool,
    /// Berkas impor yang dibiarkan di tempat aslinya (di luar folder TontonanKu).
    pub external: bool,
    pub files: Vec<StorageFile>,
    /// Thumbnail, subtitle, info.json.
    pub extras_size: i64,
    pub total_size: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrphanFile {
    pub path: String,
    pub name: String,
    pub size: i64,
    pub modified: Option<i64>,
    /// Sisa unduhan yang terhenti (.part, .ytdl, .temp).
    pub partial: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageOverview {
    pub download_dir: String,
    pub disk_total: Option<u64>,
    pub disk_free: Option<u64>,
    pub library_size: i64,
    pub videos: Vec<StorageVideo>,
    pub orphans: Vec<OrphanFile>,
    pub orphans_size: i64,
}

fn size_of(p: &str) -> (i64, bool) {
    match std::fs::metadata(p) {
        Ok(m) => (m.len() as i64, true),
        Err(_) => (0, false),
    }
}

/// Semua path yang dimiliki pustaka (berkas media, thumbnail, subtitle, info.json).
fn known_paths(videos: &[Video]) -> HashSet<PathBuf> {
    let mut set = HashSet::new();
    for v in videos {
        set.insert(PathBuf::from(&v.file_path));
        set.insert(crate::downloader::ytdlp::info_path(Path::new(&v.file_path)));
        for f in &v.files {
            set.insert(PathBuf::from(&f.file_path));
            set.insert(crate::downloader::ytdlp::info_path(Path::new(&f.file_path)));
        }
        if let Some(t) = &v.thumbnail_path {
            set.insert(PathBuf::from(t));
        }
        for s in &v.subtitles {
            set.insert(PathBuf::from(&s.path));
        }
    }
    set
}

fn is_partial(name: &str) -> bool {
    let l = name.to_lowercase();
    l.ends_with(".part") || l.ends_with(".ytdl") || l.contains(".part-frag") || l.ends_with(".temp") || l.ends_with(".tmp") || l.ends_with(".curl-err")
}

/// Berkas di folder unduhan yang tidak dimiliki video mana pun.
fn find_orphans(dir: &Path, known: &HashSet<PathBuf>, active_ids: &[String]) -> Vec<OrphanFile> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                // Folder tersembunyi (cadangan otomatis di .tontonanku) bukan berkas yatim.
                if depth < 4 && !p.file_name().map(|n| n.to_string_lossy().starts_with('.')).unwrap_or(false) {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with('.') || known.contains(&p) {
                continue;
            }
            // Berkas milik unduhan yang sedang berjalan jangan dianggap yatim.
            if active_ids.iter().any(|id| name.contains(&format!("[{id}]"))) {
                continue;
            }
            out.push(OrphanFile {
                path: p.to_string_lossy().into_owned(),
                partial: is_partial(&name),
                name,
                size: meta.len() as i64,
                modified: meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64),
            });
        }
    }
    out.sort_by(|a, b| b.size.cmp(&a.size));
    out
}

fn active_video_ids(st: &AppState) -> Vec<String> {
    use crate::downloader::JobStatus;
    st.downloads
        .list()
        .into_iter()
        .filter(|j| matches!(j.status, JobStatus::Queued | JobStatus::Paused | JobStatus::Running | JobStatus::Processing))
        .map(|j| j.video_id)
        .collect()
}

pub fn storage_overview(app: &AppHandle) -> AppResult<StorageOverview> {
    let st = state(app);
    let dir = PathBuf::from(st.settings().download_dir);
    let videos = st.db.list_videos(&VideoQuery::default())?;
    let mut items = Vec::with_capacity(videos.len());
    for v in &videos {
        let mut files: Vec<StorageFile> = v
            .files
            .iter()
            .map(|f| {
                let (size, exists) = size_of(&f.file_path);
                StorageFile { label: f.label.clone(), path: f.file_path.clone(), size, exists }
            })
            .collect();
        if files.is_empty() {
            let (size, exists) = size_of(&v.file_path);
            files.push(StorageFile {
                label: VideoFile::label_for(v.height, v.audio_only),
                path: v.file_path.clone(),
                size,
                exists,
            });
        }
        let mut extras_size = v.thumbnail_path.as_deref().map(|t| size_of(t).0).unwrap_or(0);
        extras_size += v.subtitles.iter().map(|s| size_of(&s.path).0).sum::<i64>();
        extras_size += size_of(&crate::downloader::ytdlp::info_path(Path::new(&v.file_path)).to_string_lossy()).0;
        let media: i64 = files.iter().map(|f| f.size).sum();
        items.push(StorageVideo {
            id: v.id.clone(),
            title: v.title.clone(),
            channel: v.channel.clone(),
            thumbnail_path: v.thumbnail_path.clone(),
            duration: v.duration,
            downloaded_at: v.downloaded_at,
            last_played_at: v.last_played_at,
            watched: if v.duration > 0.0 { (v.last_position / v.duration).clamp(0.0, 1.0) } else { 0.0 },
            favorite: v.favorite,
            external: !Path::new(&v.file_path).starts_with(&dir),
            files,
            extras_size,
            total_size: media + extras_size,
        });
    }
    items.sort_by(|a, b| b.total_size.cmp(&a.total_size));
    let library_size = items.iter().filter(|v| !v.external).map(|v| v.total_size).sum();
    let orphans = find_orphans(&dir, &known_paths(&videos), &active_video_ids(&st));
    let orphans_size = orphans.iter().map(|o| o.size).sum();
    Ok(StorageOverview {
        download_dir: dir.to_string_lossy().into_owned(),
        disk_total: fs4::total_space(&dir).ok(),
        disk_free: fs4::available_space(&dir).ok(),
        library_size,
        videos: items,
        orphans,
        orphans_size,
    })
}

/// Menghapus berkas yatim. Hanya berkas di dalam folder unduhan yang tidak dimiliki video.
pub fn delete_orphans(app: &AppHandle, paths: Vec<String>) -> AppResult<i64> {
    let st = state(app);
    let dir = PathBuf::from(st.settings().download_dir);
    let videos = st.db.list_videos(&VideoQuery::default())?;
    let known = known_paths(&videos);
    let active = active_video_ids(&st);
    let mut freed = 0;
    for raw in paths {
        let p = PathBuf::from(&raw);
        let inside = p.canonicalize().ok().zip(dir.canonicalize().ok()).map(|(p, d)| p.starts_with(d)).unwrap_or(false);
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !inside || known.contains(&p) || active.iter().any(|id| name.contains(&format!("[{id}]"))) || !p.is_file() {
            continue;
        }
        let size = std::fs::metadata(&p).map(|m| m.len() as i64).unwrap_or(0);
        if std::fs::remove_file(&p).is_ok() {
            freed += size;
            // Hapus folder yang jadi kosong (tetapi bukan folder unduhan itu sendiri).
            if let Some(parent) = p.parent() {
                if parent != dir {
                    let _ = std::fs::remove_dir(parent);
                }
            }
        }
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_names() {
        assert_eq!(safe_file_name("  A/B: C?  "), "A B C");
        assert_eq!(safe_file_name("..."), "Video");
        assert!(safe_file_name(&"x".repeat(400)).len() <= 150);
    }

    #[test]
    fn keeps_id_tag_when_renaming() {
        assert_eq!(new_base("Judul lama [abc123]", "Judul baru", "abc123"), "Judul baru [abc123]");
        assert_eq!(new_base("film", "Film keluarga", "lokal-1"), "Film keluarga");
    }

    #[test]
    fn renames_related_files() {
        let dir = std::env::temp_dir().join(format!("ttk-rename-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = |n: &str| dir.join(n).to_string_lossy().into_owned();
        for n in ["Lama [x1].mp4", "Lama [x1] 720p.mp4", "Lama [x1].jpg", "Lama [x1].en.vtt", "Lama [x1].info.json", "Lain.mp4"] {
            std::fs::write(dir.join(n), b"x").unwrap();
        }
        let video = Video {
            id: "x1".into(),
            source_url: String::new(),
            title: "Lama".into(),
            channel: String::new(),
            channel_id: String::new(),
            description: String::new(),
            duration: 1.0,
            width: None,
            height: None,
            filesize: 1,
            file_path: p("Lama [x1].mp4"),
            thumbnail_path: Some(p("Lama [x1].jpg")),
            subtitles: vec![Subtitle { lang: "en".into(), path: p("Lama [x1].en.vtt") }],
            audio_only: false,
            upload_date: None,
            downloaded_at: 0,
            last_position: 0.0,
            last_played_at: None,
            favorite: false,
            collection_ids: vec![],
            files: vec![VideoFile {
                label: "720p".into(),
                width: None,
                height: Some(720),
                file_path: p("Lama [x1] 720p.mp4"),
                filesize: 1,
                vcodec: None,
                acodec: None,
                fps: None,
                created_at: 0,
            }],
            available_heights: vec![],
        };
        let plan = rename_plan(&video, "Baru: hebat");
        let names: HashSet<String> = plan.iter().map(|(_, b)| b.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(plan.len(), 5);
        assert!(names.contains("Baru hebat [x1].mp4"));
        assert!(names.contains("Baru hebat [x1] 720p.mp4"));
        assert!(names.contains("Baru hebat [x1].en.vtt"));
        assert!(names.contains("Baru hebat [x1].info.json"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_id_is_stable() {
        assert_eq!(import_id("Film.MP4", 10), import_id("film.mp4", 10));
        assert_ne!(import_id("film.mp4", 10), import_id("film.mp4", 11));
        assert!(import_id("a", 1).starts_with("lokal-"));
    }
}
