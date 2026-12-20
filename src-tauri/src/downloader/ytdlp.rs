//! Semua pengetahuan tentang yt-dlp: argumen baris perintah, parsing progress,
//! klasifikasi error, dan pembacaan berkas `.info.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::db::{Subtitle, Video};
use crate::error::AppError;

/// Penanda di stdout supaya baris kita mudah dibedakan dari log yt-dlp lain.
pub const PROGRESS_TAG: &str = "TTKP|";
pub const POSTPROCESS_TAG: &str = "TTKPP|";
pub const DONE_TAG: &str = "TTKDONE|";
pub const ENTRY_TAG: &str = "TTKENTRY\t";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    Best,
    #[serde(rename = "1080p")]
    P1080,
    #[serde(rename = "720p")]
    P720,
    Audio,
}

impl Quality {
    pub fn parse(s: &str) -> Quality {
        match s {
            "1080p" => Quality::P1080,
            "720p" => Quality::P720,
            "audio" => Quality::Audio,
            _ => Quality::Best,
        }
    }

    pub fn is_audio(self) -> bool {
        matches!(self, Quality::Audio)
    }

    /// Argumen pemilihan format. Kita mengutamakan H.264 + AAC di wadah MP4
    /// karena itu yang paling pasti bisa diputar oleh WebView (WKWebView di macOS).
    fn format_args(self) -> Vec<String> {
        let sort = "vcodec:h264,res,acodec:aac".to_string();
        match self {
            Quality::Best => vec!["-f".into(), "bv*+ba/b".into(), "-S".into(), sort, "--merge-output-format".into(), "mp4".into()],
            Quality::P1080 => vec![
                "-f".into(),
                "bv*[height<=1080]+ba/b[height<=1080]/b".into(),
                "-S".into(),
                sort,
                "--merge-output-format".into(),
                "mp4".into(),
            ],
            Quality::P720 => vec![
                "-f".into(),
                "bv*[height<=720]+ba/b[height<=720]/b".into(),
                "-S".into(),
                sort,
                "--merge-output-format".into(),
                "mp4".into(),
            ],
            Quality::Audio => vec![
                "-f".into(),
                "ba[acodec^=mp4a]/ba/b".into(),
                "-x".into(),
                "--audio-format".into(),
                "m4a".into(),
            ],
        }
    }
}

/// Lokasi binary pendamping (ffmpeg, ffprobe, deno). Tauri menaruh sidecar
/// di folder yang sama dengan executable utama, tanpa akhiran target triple.
pub fn sidecar_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

fn exe_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

/// Path yt-dlp yang dipakai aplikasi. Saat pertama kali dijalankan, sidecar
/// bawaan disalin ke folder data aplikasi yang bisa ditulis, supaya
/// `yt-dlp -U` bisa memperbarui dirinya sendiri tanpa menyentuh bundle .app.
pub fn ytdlp_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    use tauri::Manager;
    let bin_dir = app.path().app_local_data_dir().ok()?.join("bin");
    let target = bin_dir.join(exe_name("yt-dlp"));
    if target.exists() {
        return Some(target);
    }
    let bundled = sidecar_dir()?.join(exe_name("yt-dlp"));
    if !bundled.exists() {
        return None;
    }
    std::fs::create_dir_all(&bin_dir).ok()?;
    std::fs::copy(&bundled, &target).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
    }
    Some(target)
}

/// Membuat perintah yt-dlp (salinan yang bisa diperbarui, atau sidecar bawaan).
pub fn command(app: &tauri::AppHandle) -> Result<tauri_plugin_shell::process::Command, AppError> {
    use tauri_plugin_shell::ShellExt;
    Ok(match ytdlp_path(app) {
        Some(path) => app.shell().command(path),
        None => app.shell().sidecar("yt-dlp")?,
    })
}

/// Argumen umum yang dipakai di setiap pemanggilan yt-dlp.
fn common_args() -> Vec<String> {
    let mut args = vec!["--no-colors".to_string(), "--no-warnings".to_string()];
    if let Some(dir) = sidecar_dir() {
        if dir.join(exe_name("ffmpeg")).exists() {
            args.push("--ffmpeg-location".into());
            args.push(dir.to_string_lossy().into_owned());
        }
        let deno = dir.join(exe_name("deno"));
        if deno.exists() {
            // YouTube kini butuh runtime JavaScript untuk memecahkan tantangan JS.
            args.push("--js-runtimes".into());
            args.push(format!("deno:{}", deno.to_string_lossy()));
        }
    }
    args
}

/// Argumen untuk membaca isi URL (video tunggal atau playlist) tanpa mengunduh.
pub fn expand_args(url: &str) -> Vec<String> {
    let mut args = common_args();
    args.extend([
        "--flat-playlist".into(),
        "--ignore-errors".into(),
        "--print".into(),
        format!("{ENTRY_TAG}%(id)s\t%(title)s\t%(ie_key,extractor_key)s\t%(webpage_url,url)s\t%(duration)s\t%(playlist_title)s"),
        url.to_string(),
    ]);
    args
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default, skip_deserializing)]
    pub playlist_title: Option<String>,
}

fn field(s: Option<&str>) -> Option<String> {
    s.map(str::trim).filter(|v| !v.is_empty() && *v != "NA").map(String::from)
}

pub fn parse_entry(line: &str) -> Option<Entry> {
    let rest = line.strip_prefix(ENTRY_TAG)?;
    let mut parts = rest.split('\t');
    let id = field(parts.next())?;
    let title = field(parts.next());
    let ie = field(parts.next()).unwrap_or_default();
    let url = field(parts.next()).unwrap_or_default();
    let duration = field(parts.next()).and_then(|d| d.parse::<f64>().ok());
    let playlist_title = field(parts.next());
    let url = if ie.eq_ignore_ascii_case("youtube") {
        format!("https://www.youtube.com/watch?v={id}")
    } else {
        url
    };
    Some(Entry { title: title.unwrap_or_else(|| id.clone()), id, url, duration, playlist_title })
}

/// Mengambil ID video dari URL YouTube (`watch?v=…`, `youtu.be/…`, `shorts/…`).
pub fn video_id_from_url(url: &str) -> Option<String> {
    let lower = url.to_lowercase();
    if let Some(q) = url.split_once('?').map(|(_, q)| q) {
        for pair in q.split(['&', '#']) {
            if let Some(v) = pair.strip_prefix("v=") {
                return field(Some(v));
            }
        }
    }
    for marker in ["youtu.be/", "/shorts/", "/live/"] {
        if let Some(pos) = lower.find(marker) {
            let rest = &url[pos + marker.len()..];
            return field(rest.split(['?', '&', '#', '/']).next());
        }
    }
    None
}

/// Argumen untuk mengunduh satu video ke `dir`.
pub fn download_args(url: &str, dir: &Path, quality: Quality) -> Vec<String> {
    let mut args = common_args();
    args.extend([
        "--newline".into(),
        "--progress".into(),
        "--no-simulate".into(),
        "--no-playlist".into(),
        "--no-mtime".into(),
        "--continue".into(),
        // Error kecil (subtitle, thumbnail) tidak menggagalkan seluruh unduhan.
        "--ignore-errors".into(),
        "--retries".into(),
        "5".into(),
        "--sleep-subtitles".into(),
        "2".into(),
        "--progress-template".into(),
        format!(
            "download:{PROGRESS_TAG}%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s"
        ),
        "--progress-template".into(),
        format!("postprocess:{POSTPROCESS_TAG}%(progress.postprocessor)s|%(progress.status)s"),
        "--print".into(),
        format!("after_move:{DONE_TAG}%(filepath)s"),
        "--write-info-json".into(),
        "--write-thumbnail".into(),
        "--convert-thumbnails".into(),
        "jpg".into(),
    ]);
    if !quality.is_audio() {
        args.extend([
            "--write-subs".into(),
            "--write-auto-subs".into(),
            "--sub-langs".into(),
            "id,en".into(),
            "--sub-format".into(),
            "vtt/best".into(),
            "--convert-subs".into(),
            "vtt".into(),
        ]);
    }
    args.extend(quality.format_args());
    args.extend([
        "-o".into(),
        dir.join("%(channel,uploader|Lainnya).80B")
            .join("%(title).150B [%(id)s].%(ext)s")
            .to_string_lossy()
            .into_owned(),
        url.to_string(),
    ]);
    args
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub downloaded: Option<u64>,
    pub total: Option<u64>,
    pub speed: Option<f64>,
    pub eta: Option<u64>,
    pub finished: bool,
}

fn num<T: std::str::FromStr>(s: &str) -> Option<T> {
    let s = s.trim();
    if s.is_empty() || s == "NA" || s == "None" {
        None
    } else {
        // yt-dlp kadang mencetak bilangan bulat sebagai float ("1234.0").
        s.parse::<T>().ok().or_else(|| {
            s.parse::<f64>().ok().and_then(|f| format!("{}", f.trunc() as i64).parse().ok())
        })
    }
}

pub fn parse_progress(line: &str) -> Option<Progress> {
    let rest = line.trim().strip_prefix(PROGRESS_TAG)?;
    let p: Vec<&str> = rest.split('|').collect();
    if p.len() < 6 {
        return None;
    }
    Some(Progress {
        finished: p[0] == "finished",
        downloaded: num(p[1]),
        total: num(p[2]).or_else(|| num(p[3])),
        speed: num(p[4]),
        eta: num(p[5]),
    })
}

/// Mengembalikan label tahap pasca-proses yang ramah pengguna.
pub fn parse_postprocess(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix(POSTPROCESS_TAG)?;
    let name = rest.split('|').next().unwrap_or("");
    Some(
        match name {
            "Merger" => "Menggabungkan video dan audio",
            "ExtractAudio" => "Mengekstrak audio",
            "FFmpegThumbnailsConvertor" | "ThumbnailsConvertor" => "Menyiapkan thumbnail",
            "FFmpegSubtitlesConvertor" | "SubtitlesConvertor" => "Menyiapkan subtitle",
            "MoveFiles" => "Memindahkan berkas",
            _ => "Memproses",
        }
        .to_string(),
    )
}

pub fn parse_done(line: &str) -> Option<PathBuf> {
    line.trim().strip_prefix(DONE_TAG).map(PathBuf::from)
}

/// Mengubah stderr yt-dlp menjadi error yang bisa dimengerti pengguna.
pub fn classify_error(stderr: &[String]) -> AppError {
    let all = stderr.join("\n");
    let lower = all.to_lowercase();
    if lower.contains("no space left on device") || lower.contains("errno 28") || lower.contains("disk full") {
        return AppError::DiskFull("Kosongkan ruang penyimpanan atau pilih folder lain di Pengaturan.".into());
    }
    if lower.contains("unsupported url") || lower.contains("is not a valid url") || lower.contains("incomplete youtube id") {
        return AppError::InvalidUrl("Alamat ini tidak dikenali sebagai video yang bisa diunduh.".into());
    }
    let friendly = if lower.contains("private video") {
        Some("Video ini privat.")
    } else if lower.contains("video unavailable") || lower.contains("this video is not available") {
        Some("Video tidak tersedia (mungkin dihapus atau dibatasi wilayah).")
    } else if lower.contains("http error 429") || lower.contains("too many requests") {
        Some("YouTube membatasi permintaan (HTTP 429, terlalu banyak unduhan). Tunggu beberapa menit, kurangi unduhan paralel di Pengaturan, lalu coba lagi.")
    } else if lower.contains("sign in to confirm") {
        Some("YouTube meminta verifikasi. Coba lagi nanti atau perbarui yt-dlp di Pengaturan.")
    } else if lower.contains("getaddrinfo")
        || lower.contains("failed to resolve")
        || lower.contains("unable to download webpage")
        || lower.contains("network is unreachable")
    {
        Some("Tidak bisa terhubung ke internet. Periksa koneksi lalu coba lagi.")
    } else if lower.contains("requested format is not available") {
        Some("Kualitas yang dipilih tidak tersedia untuk video ini. Coba pilih kualitas lain.")
    } else if lower.contains("ffmpeg") && lower.contains("not found") {
        Some("ffmpeg tidak ditemukan. Jalankan `npm run sidecars` lalu jalankan ulang aplikasi.")
    } else {
        None
    };
    if let Some(msg) = friendly {
        return AppError::YtDlp(msg.into());
    }
    let last = stderr
        .iter()
        .rev()
        .find(|l| l.contains("ERROR"))
        .or_else(|| stderr.iter().rev().find(|l| !l.trim().is_empty()))
        .map(|l| l.trim().trim_start_matches("ERROR:").trim().to_string())
        .unwrap_or_else(|| "yt-dlp berhenti tanpa pesan.".into());
    AppError::YtDlp(format!("yt-dlp gagal: {last}"))
}

/// Pesan untuk masalah yang tidak menggagalkan unduhan.
pub fn nonfatal_warning(stderr: &[String]) -> Option<String> {
    let lower = stderr.join("\n").to_lowercase();
    if lower.contains("unable to download video subtitles") || lower.contains("unable to download subtitles") {
        Some(if lower.contains("429") {
            "Video tersimpan tanpa subtitle: YouTube membatasi permintaan (HTTP 429).".into()
        } else {
            "Video tersimpan tanpa subtitle karena subtitle gagal diunduh.".into()
        })
    } else if lower.contains("unable to download video thumbnail") || lower.contains("thumbnail") && lower.contains("error") {
        Some("Video tersimpan tanpa thumbnail.".into())
    } else {
        None
    }
}

/// Membaca `.info.json` dan berkas pendamping untuk membangun entri pustaka.
pub fn build_video(file: &Path, source_url: &str, audio_only: bool) -> Result<Video, AppError> {
    let stem = file.with_extension("");
    let stem_str = stem.to_string_lossy().into_owned();
    let info_path = PathBuf::from(format!("{stem_str}.info.json"));
    let info: serde_json::Value = std::fs::read_to_string(&info_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::Value::Null);

    let s = |k: &str| info.get(k).and_then(|v| v.as_str()).map(str::to_string);
    let i = |k: &str| info.get(k).and_then(|v| v.as_i64());

    let id = s("id").unwrap_or_else(|| {
        file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    });

    let thumb = ["jpg", "webp", "png"]
        .iter()
        .map(|ext| PathBuf::from(format!("{stem_str}.{ext}")))
        .find(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned());

    let mut subtitles = Vec::new();
    if let (Some(dir), Some(name)) = (file.parent(), stem.file_name()) {
        let prefix = format!("{}.", name.to_string_lossy());
        if let Ok(read) = std::fs::read_dir(dir) {
            for entry in read.flatten() {
                let fname = entry.file_name().to_string_lossy().into_owned();
                if fname.starts_with(&prefix) && fname.ends_with(".vtt") {
                    let lang = fname[prefix.len()..fname.len() - 4].to_string();
                    subtitles.push(Subtitle { lang, path: entry.path().to_string_lossy().into_owned() });
                }
            }
        }
    }
    subtitles.sort_by(|a, b| a.lang.cmp(&b.lang));

    let filesize = std::fs::metadata(file).map(|m| m.len() as i64).unwrap_or(0);

    Ok(Video {
        id,
        source_url: s("webpage_url").unwrap_or_else(|| source_url.to_string()),
        title: s("title").unwrap_or_else(|| "Tanpa judul".into()),
        channel: s("channel").or_else(|| s("uploader")).unwrap_or_default(),
        channel_id: s("channel_id").or_else(|| s("uploader_id")).unwrap_or_default(),
        description: s("description").unwrap_or_default(),
        duration: info.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0),
        width: if audio_only { None } else { i("width") },
        height: if audio_only { None } else { i("height") },
        filesize,
        file_path: file.to_string_lossy().into_owned(),
        thumbnail_path: thumb,
        subtitles,
        audio_only,
        upload_date: s("upload_date"),
        downloaded_at: crate::db::now_ms(),
        last_position: 0.0,
        last_played_at: None,
        favorite: false,
        collection_ids: vec![],
    })
}

/// Validasi URL sederhana sebelum memanggil yt-dlp.
pub fn validate_url(input: &str) -> Result<String, AppError> {
    let url = input.trim();
    if url.is_empty() {
        return Err(AppError::InvalidUrl("Tempelkan alamat video atau playlist terlebih dulu.".into()));
    }
    let lower = url.to_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err(AppError::InvalidUrl("Alamat harus diawali dengan https://".into()));
    }
    let host = lower
        .split("://")
        .nth(1)
        .and_then(|r| r.split(['/', '?', '#']).next())
        .unwrap_or("");
    if host.is_empty() || !host.contains('.') || url.contains(char::is_whitespace) {
        return Err(AppError::InvalidUrl("Alamat tidak lengkap.".into()));
    }
    Ok(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_line() {
        let p = parse_progress("TTKP|downloading|1048576|NA|10485760|524288.5|18").unwrap();
        assert_eq!(p.downloaded, Some(1_048_576));
        assert_eq!(p.total, Some(10_485_760));
        assert_eq!(p.eta, Some(18));
        assert!(!p.finished);
        assert!(parse_progress("[download] 5%").is_none());
    }

    #[test]
    fn parses_entries() {
        let e = parse_entry("TTKENTRY\tdQw4w9WgXcQ\tJudul\tYoutube\tNA\t212.0\tDaftar Putar").unwrap();
        assert_eq!(e.url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert_eq!(e.duration, Some(212.0));
        assert_eq!(e.playlist_title.as_deref(), Some("Daftar Putar"));
        assert!(parse_entry("TTKENTRY\tabc\tJ\tYoutube\tNA").is_some());
        assert!(parse_entry("TTKENTRY\tNA\tx\ty\tz").is_none());
    }

    #[test]
    fn extracts_video_id() {
        assert_eq!(video_id_from_url("https://www.youtube.com/watch?v=abc123&list=PLx").as_deref(), Some("abc123"));
        assert_eq!(video_id_from_url("https://youtu.be/xyz?si=1").as_deref(), Some("xyz"));
        assert_eq!(video_id_from_url("https://www.youtube.com/playlist?list=PLx"), None);
    }

    #[test]
    fn validates_urls() {
        assert!(validate_url("https://youtu.be/abc").is_ok());
        assert!(matches!(validate_url("halo"), Err(AppError::InvalidUrl(_))));
        assert!(matches!(validate_url("https://"), Err(AppError::InvalidUrl(_))));
    }

    #[test]
    fn classifies_errors() {
        let e = classify_error(&["ERROR: [Errno 28] No space left on device".into()]);
        assert_eq!(e.kind(), "disk_full");
        let e = classify_error(&["ERROR: Unsupported URL: https://example.com".into()]);
        assert_eq!(e.kind(), "invalid_url");
        let e = classify_error(&["ERROR: Unable to download webpage: HTTP Error 429: Too Many Requests".into()]);
        assert!(e.to_string().contains("HTTP 429"));
        let w = nonfatal_warning(&["ERROR: Unable to download video subtitles for 'id': HTTP Error 429: Too Many Requests".into()]);
        assert!(w.unwrap().contains("tanpa subtitle"));
        let e = classify_error(&["ERROR: something odd".into()]);
        assert_eq!(e.to_string(), "yt-dlp gagal: something odd");
    }
}
