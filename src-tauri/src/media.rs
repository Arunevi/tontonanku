//! Thumbnail otomatis dari bingkai video, dan pengubahan berkas yang tidak bisa
//! diputar WebView (MKV, AVI, …) menjadi MP4.
//!
//! WebView di macOS (WKWebView) tidak bisa memutar MKV sama sekali, dan WebView2
//! di Windows hanya sebagian. Maka berkas seperti itu diubah ke MP4 dengan ffmpeg:
//! bila isinya (H.264/HEVC/VP9/AV1 + AAC/MP3) sudah cocok, cukup "dibungkus ulang"
//! (cepat, kualitas sama); bila tidak, gambarnya diubah ke H.264 dan/atau suaranya
//! ke AAC (lebih lama). Subtitle teks di dalam MKV dikeluarkan menjadi `.vtt`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_shell::process::CommandEvent;
use tauri_plugin_shell::ShellExt;

use crate::db::{Subtitle, Video};
use crate::error::{AppError, AppResult};
use crate::library;
use crate::state::AppState;
use crate::tools::{self, Tool};

/// Wadah video yang tidak bisa diputar langsung oleh WebView.
pub const VIDEO_CONVERT_EXTS: &[&str] =
    &["mkv", "avi", "wmv", "flv", "ts", "m2ts", "mts", "mpg", "mpeg", "vob", "ogv", "asf", "divx", "3gp"];
/// Berkas audio yang tidak bisa diputar di semua WebView.
pub const AUDIO_CONVERT_EXTS: &[&str] = &["wma", "ogg"];

fn ext_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// `true` bila berkas ini perlu diubah ke MP4/M4A sebelum bisa diputar.
pub fn needs_conversion(path: &Path) -> bool {
    let ext = ext_of(path);
    VIDEO_CONVERT_EXTS.contains(&ext.as_str()) || AUDIO_CONVERT_EXTS.contains(&ext.as_str())
}

fn tool_cmd(app: &AppHandle, tool: Tool) -> AppResult<tauri_plugin_shell::process::Command> {
    let exe = tools::path(tool).ok_or_else(|| tools::missing_error(tool))?;
    Ok(app.shell().command(exe))
}

/// Hasil `ffprobe -show_format -show_streams` dalam JSON.
pub async fn probe(app: &AppHandle, file: &Path) -> AppResult<Value> {
    let out = tool_cmd(app, Tool::Ffprobe)?
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(file.to_string_lossy().to_string())
        .output()
        .await?;
    Ok(serde_json::from_slice(&out.stdout).unwrap_or(Value::Null))
}

// ---------- Rencana pengubahan ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Salin apa adanya (cepat, kualitas sama).
    Copy,
    /// Ubah ke H.264 (gambar) atau AAC (suara).
    Encode,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// (indeks stream, tindakan, codec asal)
    pub video: Option<(usize, Action, String)>,
    pub audio: Option<(usize, Action, String)>,
    /// (indeks stream, kode bahasa) untuk subtitle teks yang bisa dijadikan `.vtt`.
    pub subtitles: Vec<(usize, String)>,
    pub duration: f64,
}

impl Plan {
    pub fn audio_only(&self) -> bool {
        self.video.is_none()
    }
    /// `true` bila ada yang harus di-encode ulang (lebih lama daripada sekadar dibungkus ulang).
    pub fn encodes(&self) -> bool {
        matches!(self.video, Some((_, Action::Encode, _))) || matches!(self.audio, Some((_, Action::Encode, _)))
    }
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}

fn flag(v: &Value, group: &str, k: &str) -> bool {
    v.get(group).and_then(|d| d.get(k)).and_then(|x| x.as_i64()).unwrap_or(0) == 1
}

/// Codec gambar yang bisa diputar WebView di sistem ini tanpa diubah.
fn video_copyable(os: &str, codec: &str, pix_fmt: &str) -> bool {
    // H.264 10-bit (umum di MKV anime) tidak didukung pemutar di WebView.
    let ten_bit = pix_fmt.contains("10") || pix_fmt.contains("12");
    match codec {
        "h264" => !ten_bit,
        // HEVC: macOS bisa; WebView2 di Windows bergantung pada perangkat dan ekstensi.
        "hevc" => os == "macos",
        "vp9" => true,
        // AV1: Chromium (WebView2) bisa; Mac hanya chip terbaru.
        "av1" => os == "windows",
        _ => false,
    }
}

/// Menyusun rencana pengubahan dari hasil ffprobe. `os`: "macos" | "windows" | "linux".
pub fn plan(probe: &Value, os: &str) -> Plan {
    let streams = probe.get("streams").and_then(|s| s.as_array()).cloned().unwrap_or_default();
    let index = |st: &Value, pos: usize| st.get("index").and_then(|i| i.as_u64()).map(|i| i as usize).unwrap_or(pos);

    let video = streams
        .iter()
        .enumerate()
        .find(|(_, st)| s(st, "codec_type") == "video" && !flag(st, "disposition", "attached_pic"))
        .map(|(pos, st)| {
            let codec = s(st, "codec_name").to_string();
            let action = if video_copyable(os, &codec, s(st, "pix_fmt")) { Action::Copy } else { Action::Encode };
            (index(st, pos), action, codec)
        });

    let audios: Vec<(usize, &Value)> = streams.iter().enumerate().filter(|(_, st)| s(st, "codec_type") == "audio").collect();
    let audio = audios
        .iter()
        .find(|(_, st)| flag(st, "disposition", "default"))
        .or_else(|| audios.first())
        .map(|(pos, st)| {
            let codec = s(st, "codec_name").to_string();
            let action = if matches!(codec.as_str(), "aac" | "mp3") { Action::Copy } else { Action::Encode };
            (index(st, *pos), action, codec)
        });

    let mut seen: Vec<String> = Vec::new();
    let subtitles = streams
        .iter()
        .enumerate()
        .filter(|(_, st)| {
            s(st, "codec_type") == "subtitle"
                && matches!(s(st, "codec_name"), "subrip" | "ass" | "ssa" | "webvtt" | "mov_text" | "text")
        })
        .map(|(pos, st)| {
            let raw = st.get("tags").and_then(|t| t.get("language")).and_then(|l| l.as_str()).unwrap_or("und");
            let mut lang: String = raw.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(12).collect();
            if lang.is_empty() {
                lang = "und".into();
            }
            // Dua subtitle berbahasa sama (mis. lengkap dan "signs"): beri akhiran.
            let base = lang.clone();
            let mut n = 2;
            while seen.contains(&lang) {
                lang = format!("{base}-{n}");
                n += 1;
            }
            seen.push(lang.clone());
            (index(st, pos), lang)
        })
        .collect();

    let duration = probe
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(|d| d.as_str().and_then(|x| x.parse::<f64>().ok()).or_else(|| d.as_f64()))
        .unwrap_or(0.0);

    Plan { video, audio, subtitles, duration }
}

/// Argumen ffmpeg untuk membuat berkas MP4/M4A `out` dari `src` sesuai `plan`.
pub fn convert_args(src: &Path, out: &Path, plan: &Plan) -> Vec<String> {
    let mut a: Vec<String> = ["-v", "error", "-y", "-nostdin", "-nostats", "-progress", "pipe:1", "-i"]
        .iter()
        .map(|x| x.to_string())
        .collect();
    a.push(src.to_string_lossy().into_owned());
    if let Some((i, action, codec)) = &plan.video {
        a.extend(["-map".into(), format!("0:{i}")]);
        match action {
            Action::Copy => {
                a.extend(["-c:v".into(), "copy".into()]);
                // Safari/WKWebView hanya mau HEVC bertanda hvc1.
                if codec == "hevc" {
                    a.extend(["-tag:v".into(), "hvc1".into()]);
                }
            }
            Action::Encode => a.extend(
                ["-c:v", "libx264", "-preset", "veryfast", "-crf", "21", "-pix_fmt", "yuv420p"].iter().map(|x| x.to_string()),
            ),
        }
    }
    if let Some((i, action, _)) = &plan.audio {
        a.extend(["-map".into(), format!("0:{i}")]);
        match action {
            Action::Copy => a.extend(["-c:a".into(), "copy".into()]),
            Action::Encode => a.extend(["-c:a", "aac", "-b:a", "192k", "-ac", "2"].iter().map(|x| x.to_string())),
        }
    }
    a.extend(["-sn", "-dn", "-movflags", "+faststart", "-f", "mp4"].iter().map(|x| x.to_string()));
    a.push(out.to_string_lossy().into_owned());
    a
}

/// Nama berkas hasil: `film.mkv` -> `film.mp4` (audio: `.m4a`).
pub fn converted_name(src: &Path, audio_only: bool) -> PathBuf {
    src.with_extension(if audio_only { "m4a" } else { "mp4" })
}

/// Membaca baris `out_time_us=…` dari `-progress pipe:1` (mikrodetik).
pub fn parse_progress_time(line: &str) -> Option<f64> {
    let (k, v) = line.trim().split_once('=')?;
    if k == "out_time_us" || k == "out_time_ms" {
        return v.trim().parse::<f64>().ok().filter(|x| *x >= 0.0).map(|us| us / 1_000_000.0);
    }
    None
}

pub struct Converted {
    pub file: PathBuf,
    pub audio_only: bool,
    pub subtitles: Vec<Subtitle>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
}

/// Mengubah `src` menjadi MP4/M4A di `out_dir` (nama sama, ekstensi baru).
/// `subs_dir`/`subs_base`: tempat dan awal nama `.vtt` yang dikeluarkan dari berkas.
/// `on_progress` menerima persen (0..100) dan apakah sedang di-encode ulang.
pub async fn convert(
    app: &AppHandle,
    src: &Path,
    out: &Path,
    subs_dir: &Path,
    subs_base: &str,
    on_progress: &(dyn Fn(f64, bool) + Sync),
) -> AppResult<Converted> {
    let info = probe(app, src).await?;
    let os = if cfg!(target_os = "macos") { "macos" } else if cfg!(windows) { "windows" } else { "linux" };
    let p = plan(&info, os);
    if p.video.is_none() && p.audio.is_none() {
        return Err(AppError::Other("berkas tidak berisi gambar atau suara yang bisa dibaca".into()));
    }
    let encodes = p.encodes();
    on_progress(0.0, encodes);

    let tmp = PathBuf::from(format!("{}.part", out.to_string_lossy()));
    let (mut rx, _child) = tool_cmd(app, Tool::Ffmpeg)?.args(convert_args(src, &tmp, &p)).spawn()?;
    let mut buf = String::new();
    let mut err_tail: Vec<String> = Vec::new();
    let mut code = None;
    let mut last = Instant::now() - Duration::from_secs(1);
    while let Some(ev) = rx.recv().await {
        match ev {
            CommandEvent::Stdout(bytes) => {
                buf.push_str(&String::from_utf8_lossy(&bytes));
                while let Some(pos) = buf.find('\n') {
                    let line: String = buf.drain(..=pos).collect();
                    if let Some(t) = parse_progress_time(&line) {
                        if p.duration > 0.0 && last.elapsed() >= Duration::from_millis(400) {
                            last = Instant::now();
                            on_progress((t / p.duration * 100.0).clamp(0.0, 99.0), encodes);
                        }
                    }
                }
            }
            CommandEvent::Stderr(bytes) => {
                let text = String::from_utf8_lossy(&bytes).trim().to_string();
                if !text.is_empty() {
                    err_tail.push(text);
                    if err_tail.len() > 10 {
                        err_tail.remove(0);
                    }
                }
            }
            CommandEvent::Terminated(t) => {
                code = t.code;
                break;
            }
            _ => {}
        }
    }
    if code != Some(0) || !tmp.exists() {
        let _ = std::fs::remove_file(&tmp);
        log::warn!("ffmpeg gagal mengubah {}: {}", src.display(), err_tail.join(" | "));
        return Err(AppError::Other("berkas tidak bisa diubah ke format yang bisa diputar".into()));
    }
    std::fs::rename(&tmp, out)?;
    on_progress(100.0, encodes);

    // Subtitle teks di dalam berkas -> .vtt di samping hasil.
    let mut subtitles = Vec::new();
    for (idx, lang) in &p.subtitles {
        let dest = subs_dir.join(format!("{subs_base}.{lang}.vtt"));
        let ok = tool_cmd(app, Tool::Ffmpeg)?
            .args(["-v", "error", "-y", "-nostdin", "-i"])
            .arg(src.to_string_lossy().to_string())
            .args(["-map", &format!("0:{idx}"), "-f", "webvtt"])
            .arg(dest.to_string_lossy().to_string())
            .output()
            .await
            .map(|o| o.status.success())
            .unwrap_or(false);
        if ok && dest.exists() {
            subtitles.push(Subtitle { lang: lang.clone(), path: dest.to_string_lossy().into_owned() });
        }
    }

    let codec_after = |x: &Option<(usize, Action, String)>, enc: &str| {
        x.as_ref().map(|(_, a, c)| if *a == Action::Encode { enc.to_string() } else { c.clone() })
    };
    Ok(Converted {
        file: out.to_path_buf(),
        audio_only: p.audio_only(),
        subtitles,
        vcodec: codec_after(&p.video, "h264"),
        acodec: codec_after(&p.audio, "aac"),
    })
}

pub const EVENT_CONVERT: &str = "media://convert";

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertProgress {
    pub video_id: String,
    pub percent: f64,
    pub stage: String,
    pub done: bool,
}

static CONVERTING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Mengubah berkas video yang sudah ada di galeri (mis. MKV dari versi lama)
/// menjadi MP4. Berkas di folder TontonanKu diganti; berkas impor yang dibiarkan
/// di tempat aslinya tidak disentuh, hasilnya disimpan di `<folder unduhan>/Impor`.
pub async fn convert_existing(app: &AppHandle, id: &str, file_path: &str) -> AppResult<Video> {
    let st = app.state::<AppState>();
    let video = st.db.get_video(id)?;
    let old = video
        .files
        .iter()
        .find(|f| f.file_path == file_path)
        .cloned()
        .ok_or_else(|| AppError::NotFound("berkas video".into()))?;
    let src = PathBuf::from(&old.file_path);
    if !src.exists() {
        return Err(AppError::NotFound("berkas video di disk".into()));
    }
    {
        let mut busy = CONVERTING.lock().map_err(|_| AppError::Other("sibuk".into()))?;
        if !busy.get_or_insert_with(HashSet::new).insert(id.to_string()) {
            return Err(AppError::Other("Video ini sedang diubah ke MP4.".into()));
        }
    }
    let result = convert_existing_inner(app, &video, &old, &src).await;
    if let Ok(mut busy) = CONVERTING.lock() {
        if let Some(b) = busy.as_mut() {
            b.remove(id);
        }
    }
    let _ = app.emit(
        EVENT_CONVERT,
        ConvertProgress { video_id: id.to_string(), percent: 100.0, stage: String::new(), done: true },
    );
    result
}

async fn convert_existing_inner(app: &AppHandle, video: &Video, old: &crate::db::VideoFile, src: &Path) -> AppResult<Video> {
    let st = app.state::<AppState>();
    let download_dir = PathBuf::from(st.settings().download_dir);
    let ours = src.starts_with(&download_dir);
    let audio_only = old.label == "audio";
    let target = converted_name(src, audio_only);
    let out = if ours && !target.exists() {
        target
    } else {
        let dir = download_dir.join("Impor");
        std::fs::create_dir_all(&dir)?;
        let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "video.mp4".into());
        let first = dir.join(&name);
        if first.exists() {
            let stem = Path::new(&name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let ext = Path::new(&name).extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
            (2..).map(|n| dir.join(format!("{stem} ({n}).{ext}"))).find(|p| !p.exists()).unwrap_or(first)
        } else {
            first
        }
    };
    let free_needed = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0) + 200 * 1024 * 1024;
    if let Some(parent) = out.parent() {
        if fs4::available_space(parent).map(|f| f < free_needed).unwrap_or(false) {
            return Err(AppError::DiskFull("Ruang penyimpanan tidak cukup untuk mengubah video ini ke MP4.".into()));
        }
    }
    let dir = out.parent().map(PathBuf::from).unwrap_or_default();
    let base = out.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = src.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
    let vid = video.id.clone();
    let progress = |pct: f64, encodes: bool| {
        let stage = if encodes { format!("Mengubah {ext} ke MP4") } else { format!("Membungkus ulang {ext} ke MP4") };
        let _ = app.emit(EVENT_CONVERT, ConvertProgress { video_id: vid.clone(), percent: pct, stage, done: false });
    };
    let c = convert(app, src, &out, &dir, &base, &progress).await?;
    library::allow_path(app, &c.file);
    let new_file = crate::db::VideoFile {
        file_path: c.file.to_string_lossy().into_owned(),
        filesize: std::fs::metadata(&c.file).map(|m| m.len() as i64).unwrap_or(0),
        vcodec: c.vcodec.clone(),
        acodec: c.acodec.clone(),
        ..old.clone()
    };
    st.db.replace_file(&video.id, &old.file_path, &new_file)?;
    if !c.subtitles.is_empty() {
        let mut subs = video.subtitles.clone();
        for s in &c.subtitles {
            library::allow_path(app, Path::new(&s.path));
            if !subs.iter().any(|x| x.lang == s.lang) {
                subs.push(s.clone());
            }
        }
        st.db.set_subtitles(&video.id, &subs)?;
    }
    if ours {
        let _ = std::fs::remove_file(src);
    }
    let _ = app.emit(library::EVENT_LIBRARY_CHANGED, &video.id);
    st.db.get_video(&video.id)
}

// ---------- Thumbnail ----------

/// Argumen ffmpeg untuk satu gambar thumbnail. `at`: detik (None = dari awal).
pub fn thumb_args(file: &Path, out: &Path, at: Option<f64>, audio_only: bool) -> Vec<String> {
    let mut a: Vec<String> = ["-v", "error", "-y", "-nostdin"].iter().map(|x| x.to_string()).collect();
    if let Some(t) = at.filter(|t| *t > 0.0) {
        a.extend(["-ss".into(), format!("{t:.2}")]);
    }
    a.push("-i".into());
    a.push(file.to_string_lossy().into_owned());
    // Video: pilih bingkai paling "mewakili" dari ~2 detik pertama setelah titik
    // lompat (menghindari layar hitam). Audio: sampul album yang tertanam, bila ada.
    let vf = if audio_only { "scale='min(640,iw)':-2" } else { "thumbnail=48,scale='min(640,iw)':-2" };
    a.extend(["-an", "-sn", "-frames:v", "1", "-vf", vf, "-q:v", "3", "-update", "1"].iter().map(|x| x.to_string()));
    a.push(out.to_string_lossy().into_owned());
    a
}

/// Membuat thumbnail `out` dari `file`. Video: bingkai di sekitar 10% durasi
/// (paling lambat detik ke-30); bila gagal, dari awal. Audio: sampul tertanam.
pub async fn make_thumbnail(app: &AppHandle, file: &Path, out: &Path, duration: f64, audio_only: bool) -> bool {
    let Ok(_) = tool_cmd(app, Tool::Ffmpeg) else { return false };
    let mut tries: Vec<Option<f64>> = vec![None];
    if !audio_only && duration > 1.0 {
        tries.insert(0, Some((duration * 0.1).min(30.0)));
    }
    for at in tries {
        let Ok(cmd) = tool_cmd(app, Tool::Ffmpeg) else { return false };
        let ok = cmd
            .args(thumb_args(file, out, at, audio_only))
            .output()
            .await
            .map(|o| o.status.success())
            .unwrap_or(false);
        if ok && std::fs::metadata(out).map(|m| m.len() > 0).unwrap_or(false) {
            library::allow_path(app, out);
            return true;
        }
        let _ = std::fs::remove_file(out);
    }
    false
}

fn safe_id(id: &str) -> String {
    let s: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(80).collect();
    if s.is_empty() { "video".into() } else { s }
}

/// Tempat thumbnail baru untuk video: di samping berkasnya bila berkas ada di
/// folder TontonanKu, atau di folder data aplikasi bila berkas impor dibiarkan
/// di tempat aslinya (supaya tidak menulis ke folder milik pengguna).
pub fn thumb_target(app: &AppHandle, video: &Video) -> Option<PathBuf> {
    let file = Path::new(&video.file_path);
    let download_dir = PathBuf::from(app.state::<AppState>().settings().download_dir);
    if file.starts_with(&download_dir) {
        return Some(file.with_extension("jpg"));
    }
    let dir = app.path().app_data_dir().ok()?.join("thumbnail");
    std::fs::create_dir_all(&dir).ok()?;
    library::allow_dir(app, &dir);
    Some(dir.join(format!("{}.jpg", safe_id(&video.id))))
}

/// Membuat thumbnail untuk satu video (bila belum ada) dan menyimpannya ke pustaka.
pub async fn ensure_thumbnail(app: &AppHandle, video: &Video) -> bool {
    if !Path::new(&video.file_path).exists() {
        return false;
    }
    let Some(out) = thumb_target(app, video) else { return false };
    if !make_thumbnail(app, Path::new(&video.file_path), &out, video.duration, video.audio_only).await {
        return false;
    }
    app.state::<AppState>().db.set_thumbnail(&video.id, Some(&out.to_string_lossy())).is_ok()
}

fn thumb_missing(v: &Video) -> bool {
    match &v.thumbnail_path {
        None => true,
        Some(t) => !Path::new(t).exists(),
    }
}

/// Video yang sudah dicoba tetapi tidak bisa dibuatkan thumbnail (sesi ini).
static FAILED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static WAKE: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Minta pekerja thumbnail memeriksa pustaka sekarang (mis. setelah unduhan selesai).
pub fn kick() {
    WAKE.notify_one();
}

async fn backfill(app: &AppHandle) {
    if tools::path(Tool::Ffmpeg).is_none() {
        return;
    }
    let Ok(videos) = app.state::<AppState>().db.list_videos(&crate::db::VideoQuery::default()) else { return };
    let mut made = 0usize;
    let mut last_emit = Instant::now();
    for v in videos.iter().filter(|v| thumb_missing(v) && Path::new(&v.file_path).exists()) {
        let failed = FAILED.lock().ok().map(|f| f.as_ref().map(|s| s.contains(&v.id)).unwrap_or(false)).unwrap_or(false);
        if failed {
            continue;
        }
        if ensure_thumbnail(app, v).await {
            made += 1;
        } else if let Ok(mut f) = FAILED.lock() {
            f.get_or_insert_with(HashSet::new).insert(v.id.clone());
        }
        // Galeri dimuat ulang paling sering tiap 2 detik, bukan untuk setiap video.
        if made > 0 && last_emit.elapsed() >= Duration::from_secs(2) {
            let _ = app.emit(library::EVENT_LIBRARY_CHANGED, &v.id);
            made = 0;
            last_emit = Instant::now();
        }
    }
    if made > 0 {
        let _ = app.emit(library::EVENT_LIBRARY_CHANGED, "thumbnail");
    }
}

/// Melengkapi thumbnail video lama yang belum punya: saat aplikasi dibuka, setelah
/// alat (ffmpeg) selesai diunduh, dan setiap ada unduhan baru.
pub fn start_worker(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        loop {
            backfill(&app).await;
            let _ = tokio::time::timeout(Duration::from_secs(60), WAKE.notified()).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mkv_probe() -> Value {
        json!({
            "format": { "duration": "1440.5" },
            "streams": [
                { "index": 0, "codec_type": "video", "codec_name": "h264", "pix_fmt": "yuv420p10le" },
                { "index": 1, "codec_type": "audio", "codec_name": "flac", "disposition": { "default": 0 } },
                { "index": 2, "codec_type": "audio", "codec_name": "aac", "disposition": { "default": 1 } },
                { "index": 3, "codec_type": "subtitle", "codec_name": "ass", "tags": { "language": "ind" } },
                { "index": 4, "codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle", "tags": { "language": "eng" } },
                { "index": 5, "codec_type": "subtitle", "codec_name": "subrip", "tags": { "language": "ind" } },
                { "index": 6, "codec_type": "video", "codec_name": "mjpeg", "disposition": { "attached_pic": 1 } }
            ]
        })
    }

    #[test]
    fn plans_ten_bit_mkv() {
        let p = plan(&mkv_probe(), "macos");
        assert_eq!(p.video, Some((0, Action::Encode, "h264".into())));
        assert_eq!(p.audio, Some((2, Action::Copy, "aac".into())));
        assert_eq!(p.subtitles, vec![(3, "ind".into()), (5, "ind-2".into())]);
        assert!((p.duration - 1440.5).abs() < 1e-6);
        assert!(p.encodes());
    }

    #[test]
    fn copies_compatible_streams() {
        let probe = json!({
            "format": { "duration": "60" },
            "streams": [
                { "index": 0, "codec_type": "video", "codec_name": "hevc", "pix_fmt": "yuv420p10le" },
                { "index": 1, "codec_type": "audio", "codec_name": "opus" }
            ]
        });
        let mac = plan(&probe, "macos");
        assert_eq!(mac.video, Some((0, Action::Copy, "hevc".into())));
        assert_eq!(mac.audio, Some((1, Action::Encode, "opus".into())));
        let args = convert_args(Path::new("a.mkv"), Path::new("a.mp4.part"), &mac);
        assert!(args.windows(2).any(|w| w[0] == "-tag:v" && w[1] == "hvc1"));
        assert!(args.windows(2).any(|w| w[0] == "-c:a" && w[1] == "aac"));
        let win = plan(&probe, "windows");
        assert_eq!(win.video.unwrap().1, Action::Encode);
    }

    #[test]
    fn audio_only_and_names() {
        let probe = json!({ "streams": [ { "index": 0, "codec_type": "audio", "codec_name": "wmav2" } ] });
        let p = plan(&probe, "windows");
        assert!(p.audio_only());
        assert_eq!(converted_name(Path::new("/x/lagu.wma"), true), PathBuf::from("/x/lagu.m4a"));
        assert_eq!(converted_name(Path::new("/x/film.mkv"), false), PathBuf::from("/x/film.mp4"));
        assert!(needs_conversion(Path::new("/x/FILM.MKV")));
        assert!(!needs_conversion(Path::new("/x/film.mp4")));
    }

    #[test]
    fn parses_progress() {
        assert_eq!(parse_progress_time("out_time_us=2500000\n"), Some(2.5));
        assert_eq!(parse_progress_time("out_time_ms=1000000"), Some(1.0));
        assert_eq!(parse_progress_time("out_time_us=N/A"), None);
        assert_eq!(parse_progress_time("frame=10"), None);
    }

    #[test]
    fn thumb_args_seek_and_filter() {
        let a = thumb_args(Path::new("v.mp4"), Path::new("v.jpg"), Some(12.0), false);
        assert_eq!(&a[4..6], &["-ss".to_string(), "12.00".to_string()]);
        assert!(a.iter().any(|x| x.starts_with("thumbnail=")));
        let b = thumb_args(Path::new("a.m4a"), Path::new("a.jpg"), None, true);
        assert!(!b.contains(&"-ss".to_string()));
    }
}
