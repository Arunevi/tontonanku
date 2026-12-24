//! Semua pengetahuan tentang yt-dlp: argumen baris perintah, parsing progress,
//! klasifikasi error, dan pembacaan berkas `.info.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::db::{Subtitle, Video, VideoFile};
use crate::error::AppError;

/// Penanda di stdout supaya baris kita mudah dibedakan dari log yt-dlp lain.
pub const PROGRESS_TAG: &str = "TTKP|";
pub const POSTPROCESS_TAG: &str = "TTKPP|";
pub const DONE_TAG: &str = "TTKDONE|";
pub const ENTRY_TAG: &str = "TTKENTRY\t";
pub const META_TAG: &str = "TTKMETA|";

/// Kualitas unduhan: "best", tinggi tertentu ("1080p", "480p", …) atau "audio".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Quality {
    Best,
    Height(u32),
    Audio,
}

impl Quality {
    pub fn parse(s: &str) -> Quality {
        let s = s.trim().to_ascii_lowercase();
        match s.as_str() {
            "audio" => Quality::Audio,
            "best" | "" => Quality::Best,
            _ => s
                .strip_suffix('p')
                .and_then(|n| n.parse::<u32>().ok())
                .filter(|h| (100..=4320).contains(h))
                .map(Quality::Height)
                .unwrap_or(Quality::Best),
        }
    }

    pub fn is_audio(self) -> bool {
        matches!(self, Quality::Audio)
    }

    /// Label stabil yang dipakai di UI dan database ("best", "720p", "audio").
    pub fn label(self) -> String {
        match self {
            Quality::Best => "best".into(),
            Quality::Height(h) => format!("{h}p"),
            Quality::Audio => "audio".into(),
        }
    }

    /// Argumen pemilihan format. Kita mengutamakan H.264 + AAC di wadah MP4
    /// karena itu yang paling pasti bisa diputar oleh WebView (WKWebView di macOS).
    ///
    /// YouTube hanya menyediakan H.264 sampai 1080p; 1440p dan 4K hanya ada dalam VP9/AV1.
    /// Karena itu, di atas 1080p kita ambil VP9 (didukung WebView macOS 11+ dan WebView2),
    /// bukan AV1 yang hanya bisa diputar di Mac dengan chip M3 ke atas.
    fn format_args(self) -> Vec<String> {
        let sort = "vcodec:h264,res,acodec:aac".to_string();
        let video = |f: String| vec!["-f".into(), f, "-S".into(), sort.clone(), "--merge-output-format".into(), "mp4".into()];
        match self {
            Quality::Best => video(format!("bv*[height>{H264_MAX}]{VP9}+ba/bv*+ba/b")),
            Quality::Height(h) if h > H264_MAX => {
                video(format!("bv*[height<={h}][height>{H264_MAX}]{VP9}+ba/bv*[height<={h}]+ba/b[height<={h}]/b"))
            }
            Quality::Height(h) => video(format!("bv*[height<={h}]+ba/b[height<={h}]/b")),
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

/// Resolusi tertinggi yang biasanya tersedia dalam H.264 (YouTube).
const H264_MAX: u32 = 1080;
/// Filter format VP9 untuk resolusi di atas [`H264_MAX`].
const VP9: &str = "[vcodec~='^vp0?9']";

fn is_vp9(vcodec: &str) -> bool {
    vcodec.starts_with("vp9") || vcodec.starts_with("vp09")
}

impl Serialize for Quality {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.label())
    }
}

impl<'de> Deserialize<'de> for Quality {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Ok(Quality::parse(&s))
    }
}

/// Membuat perintah yt-dlp. Gagal bila alat belum diunduh.
pub fn command(app: &tauri::AppHandle) -> Result<tauri_plugin_shell::process::Command, AppError> {
    crate::tools::command(app, crate::tools::Tool::YtDlp)
}

/// Argumen umum yang dipakai di setiap pemanggilan yt-dlp.
fn common_args() -> Vec<String> {
    let mut args = vec!["--no-colors".to_string(), "--no-warnings".to_string()];
    args.extend(crate::tools::ytdlp_tool_args());
    if cfg!(target_os = "android") {
        // Penyimpanan bersama Android menolak nama berkas yang memuat : ? " * | < >.
        args.push("--windows-filenames".into());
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
        // Dua kolom terakhir (tinggi & codec tiap format) hanya terisi untuk video tunggal;
        // entri playlist yang "flat" tidak punya daftar format.
        format!("{ENTRY_TAG}%(id)s\t%(title)s\t%(ie_key,extractor_key)s\t%(webpage_url,url)s\t%(duration)s\t%(playlist_title)s\t%(formats.:.height)j\t%(formats.:.vcodec)j"),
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
    /// Resolusi video yang tersedia di sumber (tinggi piksel, menurun). Kosong bila tidak diketahui.
    #[serde(default)]
    pub heights: Vec<u32>,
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
    let heights = match (field(parts.next()), field(parts.next())) {
        (Some(h), Some(v)) => {
            let hs: Vec<Option<f64>> = serde_json::from_str(&h).unwrap_or_default();
            let vs: Vec<Option<String>> = serde_json::from_str(&v).unwrap_or_default();
            playable_heights(hs.iter().map(|h| h.map(|x| x as i64)).zip(vs.iter().map(|v| v.as_deref())))
        }
        _ => Vec::new(),
    };
    let url = if ie.eq_ignore_ascii_case("youtube") {
        format!("https://www.youtube.com/watch?v={id}")
    } else {
        url
    };
    Some(Entry { title: title.unwrap_or_else(|| id.clone()), id, url, duration, playlist_title, heights })
}

/// Memilih tinggi video yang bisa diputar WebView dari daftar format (tinggi, vcodec).
/// Diutamakan H.264; bila sumber tidak punya H.264 sama sekali, semua format video dipakai.
pub fn playable_heights<'a>(formats: impl Iterator<Item = (Option<i64>, Option<&'a str>)>) -> Vec<u32> {
    let video: Vec<(u32, bool, bool)> = formats
        .filter_map(|(h, v)| {
            let h = h.filter(|h| *h >= 100)? as u32;
            let v = v.unwrap_or("none").to_ascii_lowercase();
            if v == "none" {
                return None;
            }
            Some((h, v.starts_with("avc") || v.starts_with("h264"), is_vp9(&v)))
        })
        .collect();
    // H.264 bila ada; di atas resolusi H.264 tertinggi, VP9 juga dihitung (sama dengan
    // pemilihan format saat mengunduh). Tanpa H.264 sama sekali, semua resolusi dipakai.
    let max_h264 = video.iter().filter(|(_, h264, _)| *h264).map(|(h, ..)| *h).max();
    let mut out: Vec<u32> = video
        .into_iter()
        .filter(|(h, h264, vp9)| match max_h264 {
            None => true,
            Some(max) => *h264 || (*vp9 && *h > max),
        })
        .map(|(h, ..)| h)
        .collect();
    out.sort_unstable_by(|a, b| b.cmp(a));
    out.dedup();
    out
}

/// Tinggi yang tersedia menurut berkas `.info.json` hasil unduhan.
pub fn heights_from_info(info: &serde_json::Value) -> Vec<u32> {
    let Some(formats) = info.get("formats").and_then(|f| f.as_array()) else { return Vec::new() };
    playable_heights(formats.iter().map(|f| {
        (f.get("height").and_then(|h| h.as_i64()), f.get("vcodec").and_then(|v| v.as_str()))
    }))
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
///
/// `extra` berarti video ini sudah ada di pustaka dan yang diunduh adalah resolusi
/// tambahan: berkasnya diberi akhiran resolusi, dan info/thumbnail/subtitle tidak
/// diunduh ulang.
pub fn download_args(url: &str, dir: &Path, quality: Quality, extra: bool) -> Vec<String> {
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
        format!("after_move:{META_TAG}%(height)s|%(width)s|%(vcodec)s|%(acodec)s|%(fps)s"),
        "--print".into(),
        format!("after_move:{DONE_TAG}%(filepath)s"),
    ]);
    if !extra {
        args.extend([
            "--write-info-json".into(),
            "--write-thumbnail".into(),
            "--convert-thumbnails".into(),
            "jpg".into(),
        ]);
    }
    if !quality.is_audio() && !extra {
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
    let name = match (extra, quality) {
        (false, _) => "%(title).150B [%(id)s].%(ext)s",
        (true, Quality::Audio) => "%(title).150B [%(id)s] audio.%(ext)s",
        (true, _) => "%(title).150B [%(id)s] %(height)sp.%(ext)s",
    };
    args.extend([
        "-o".into(),
        dir.join("%(channel,uploader|Lainnya).80B").join(name).to_string_lossy().into_owned(),
        url.to_string(),
    ]);
    args
}

/// Argumen untuk mengunduh subtitle saja (tanpa video) di samping berkas `file`.
/// `langs` mengikuti format `--sub-langs` yt-dlp, mis. `id,en` atau `ja`.
pub fn subtitle_args(url: &str, file: &Path, langs: &str) -> Vec<String> {
    let mut args = common_args();
    // `%` di nama berkas harus di-escape agar tidak dibaca sebagai template yt-dlp.
    let stem = file.with_extension("").to_string_lossy().replace('%', "%%");
    args.extend([
        "--skip-download".into(),
        "--no-playlist".into(),
        "--no-simulate".into(),
        "--write-subs".into(),
        "--write-auto-subs".into(),
        "--sub-langs".into(),
        langs.to_string(),
        "--sub-format".into(),
        "vtt/best".into(),
        "--convert-subs".into(),
        "vtt".into(),
        "--retries".into(),
        "3".into(),
        "-o".into(),
        format!("{stem}.%(ext)s"),
        url.to_string(),
    ]);
    args
}

/// Info teknis berkas hasil unduhan, dicetak yt-dlp setelah berkas dipindah.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileMeta {
    pub height: Option<i64>,
    pub width: Option<i64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub fps: Option<f64>,
}

pub fn parse_meta(line: &str) -> Option<FileMeta> {
    let rest = line.trim().strip_prefix(META_TAG)?;
    let p: Vec<&str> = rest.split('|').collect();
    let get = |i: usize| field(p.get(i).copied()).filter(|v| v != "none");
    Some(FileMeta {
        height: get(0).and_then(|v| num::<i64>(&v)),
        width: get(1).and_then(|v| num::<i64>(&v)),
        vcodec: get(2),
        acodec: get(3),
        fps: get(4).and_then(|v| v.parse().ok()),
    })
}

/// Membaca daftar subtitle `.vtt` di samping berkas video.
pub fn scan_subtitles(file: &Path) -> Vec<Subtitle> {
    let stem = file.with_extension("");
    let mut subtitles = Vec::new();
    if let (Some(dir), Some(name)) = (file.parent(), stem.file_name()) {
        let prefix = format!("{}.", name.to_string_lossy());
        if let Ok(read) = std::fs::read_dir(dir) {
            for entry in read.flatten() {
                let fname = entry.file_name().to_string_lossy().into_owned();
                if fname.starts_with(&prefix) && fname.ends_with(".vtt") {
                    let lang = fname[prefix.len()..fname.len() - 4].to_string();
                    // Lewati berkas rendisi lain (mis. "judul [id] 720p.en.vtt" tidak dibuat, tapi jaga-jaga).
                    if lang.is_empty() || lang.contains(' ') {
                        continue;
                    }
                    subtitles.push(Subtitle { lang, path: entry.path().to_string_lossy().into_owned() });
                }
            }
        }
    }
    subtitles.sort_by(|a, b| a.lang.cmp(&b.lang));
    subtitles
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

/// Tanda yt-dlp sudah ketinggalan dari perubahan YouTube (atau situs lain), sehingga
/// memperbaruinya kemungkinan besar menyelesaikan masalah.
pub fn looks_outdated(log: &str) -> bool {
    let l = log.to_lowercase();
    [
        "http error 403",
        "sign in to confirm",
        "nsig extraction failed",
        "signature extraction failed",
        "challenge solving failed",
        "unable to extract",
        "only images are available",
        "please report this issue on",
    ]
    .iter()
    .any(|k| l.contains(k))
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
    } else if lower.contains("http error 403") {
        Some("Situs menolak unduhan ini (HTTP 403). yt-dlp sudah dicoba diperbarui otomatis. Coba lagi beberapa menit lagi atau lewat jaringan lain.")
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

/// Apakah stderr menunjukkan subtitle gagal diunduh (bukan sekadar tidak tersedia).
pub fn subtitles_failed(stderr: &[String]) -> bool {
    let lower = stderr.join("\n").to_lowercase();
    lower.contains("unable to download video subtitles") || lower.contains("unable to download subtitles")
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

fn vtt_time(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    let mut total = 0.0;
    for p in &parts {
        total = total * 60.0 + p.replace(',', ".").parse::<f64>().ok()?;
    }
    (!parts.is_empty()).then_some(total)
}

fn strip_tags(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut depth = 0;
    for ch in line.chars() {
        match ch {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Merapikan subtitle otomatis YouTube. Formatnya "bergulir": setiap cue mengulang
/// baris sebelumnya dan memuat tag waktu per kata, sehingga tampil dobel dan
/// berkedip di pemutar. Hasilnya satu baris baru per cue, seperti di YouTube.
/// Mengembalikan `None` bila berkas bukan format bergulir (subtitle buatan manusia).
pub fn clean_vtt(input: &str) -> Option<String> {
    let rolling = input.contains("</c>") || input.contains("><c>") || input.contains("<00:");
    if !rolling {
        return None;
    }
    let normalized = input.replace("\r\n", "\n");
    let mut out = String::from("WEBVTT\n");
    let mut prev: Vec<String> = Vec::new();
    for block in normalized.split("\n\n") {
        let mut timing: Option<&str> = None;
        let mut text: Vec<String> = Vec::new();
        for line in block.lines() {
            if timing.is_none() {
                if line.contains("-->") {
                    timing = Some(line);
                }
                continue;
            }
            let clean = strip_tags(line).trim().to_string();
            if !clean.is_empty() {
                text.push(clean);
            }
        }
        let Some(timing) = timing else { continue };
        let mut it = timing.split_whitespace();
        let (Some(start), Some(_), Some(end)) = (it.next(), it.next(), it.next()) else { continue };
        let (Some(a), Some(b)) = (vtt_time(start), vtt_time(end)) else { continue };
        // Cue 10 ms hanya "membekukan" baris sebelumnya; tidak perlu ditampilkan.
        if b - a < 0.05 {
            continue;
        }
        let fresh: Vec<&String> = text.iter().filter(|l| !prev.contains(l)).collect();
        let joined = fresh.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n");
        prev = text.clone();
        if joined.is_empty() {
            continue;
        }
        out.push_str(&format!("\n{start} --> {end}\n{joined}\n"));
    }
    Some(out)
}

/// Menerapkan [`clean_vtt`] pada berkas di disk (diam-diam bila gagal).
pub fn clean_vtt_file(path: &Path) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    if let Some(clean) = clean_vtt(&text) {
        let _ = std::fs::write(path, clean);
    }
}

/// Membaca `.info.json` dan berkas pendamping untuk membangun entri pustaka.
pub fn build_video(file: &Path, source_url: &str, audio_only: bool, meta: &FileMeta) -> Result<Video, AppError> {
    let stem = file.with_extension("");
    let stem_str = stem.to_string_lossy().into_owned();
    let info = read_info(file);

    let s = |k: &str| info.get(k).and_then(|v| v.as_str()).map(str::to_string);
    let i = |k: &str| info.get(k).and_then(|v| v.as_i64());

    let id = s("id").unwrap_or_else(|| {
        file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    });

    let thumb = ["jpg", "jpeg", "webp", "png"]
        .iter()
        .map(|ext| PathBuf::from(format!("{stem_str}.{ext}")))
        .find(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned());

    let subtitles = scan_subtitles(file);
    for s in &subtitles {
        clean_vtt_file(Path::new(&s.path));
    }

    let filesize = std::fs::metadata(file).map(|m| m.len() as i64).unwrap_or(0);
    let width = if audio_only { None } else { meta.width.or_else(|| i("width")) };
    let height = if audio_only { None } else { meta.height.or_else(|| i("height")) };
    let primary = VideoFile {
        label: VideoFile::label_for(height, audio_only),
        width,
        height,
        file_path: file.to_string_lossy().into_owned(),
        filesize,
        vcodec: meta.vcodec.clone().or_else(|| s("vcodec")).filter(|v| v != "none"),
        acodec: meta.acodec.clone().or_else(|| s("acodec")).filter(|v| v != "none"),
        fps: meta.fps.or_else(|| info.get("fps").and_then(|v| v.as_f64())),
        created_at: crate::db::now_ms(),
    };

    Ok(Video {
        id,
        source_url: s("webpage_url").unwrap_or_else(|| source_url.to_string()),
        title: s("title").unwrap_or_else(|| "Tanpa judul".into()),
        channel: s("channel").or_else(|| s("uploader")).unwrap_or_default(),
        channel_id: s("channel_id").or_else(|| s("uploader_id")).unwrap_or_default(),
        description: s("description").unwrap_or_default(),
        duration: info.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0),
        width,
        height,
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
        files: vec![primary],
        available_heights: heights_from_info(&info),
    })
}

/// Path `.info.json` milik berkas video utama.
pub fn info_path(file: &Path) -> PathBuf {
    PathBuf::from(format!("{}.info.json", file.with_extension("").to_string_lossy()))
}

pub fn read_info(file: &Path) -> serde_json::Value {
    std::fs::read_to_string(info_path(file))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::Value::Null)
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
    fn detects_outdated_ytdlp() {
        assert!(looks_outdated("ERROR: unable to download video data: HTTP Error 403: Forbidden"));
        assert!(!looks_outdated("ERROR: [youtube] abc: Private video"));
        assert!(!looks_outdated("ERROR: unable to download video data: HTTP Error 429: Too Many Requests"));
        let e = classify_error(&["ERROR: unable to download video data: HTTP Error 403: Forbidden".into()]);
        assert!(e.to_string().contains("403"));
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
    fn parses_quality() {
        assert_eq!(Quality::parse("1080p"), Quality::Height(1080));
        assert_eq!(Quality::parse("480P"), Quality::Height(480));
        assert_eq!(Quality::parse("audio"), Quality::Audio);
        assert_eq!(Quality::parse("aneh"), Quality::Best);
        assert_eq!(Quality::Height(720).label(), "720p");
        assert_eq!(serde_json::to_string(&Quality::Height(360)).unwrap(), "\"360p\"");
        let q: Quality = serde_json::from_str("\"best\"").unwrap();
        assert_eq!(q, Quality::Best);
    }

    #[test]
    fn parses_entry_heights() {
        let line = "TTKENTRY\tabc\tJudul\tYoutube\tNA\t60\tNA\t[null, 144, 360, 360, 720, 1080, 1440]\t[\"none\", \"avc1.4d400c\", \"avc1.4d401e\", \"vp9\", \"avc1.4d401f\", \"avc1.640028\", \"vp9\"]";
        let e = parse_entry(line).unwrap();
        assert_eq!(e.heights, vec![1440, 1080, 720, 360, 144]);
        // 4K hanya AV1: tidak ditawarkan karena yang terunduh tetap 1080p.
        let av1 = playable_heights(
            [(Some(2160), Some("av01.0.12M.08")), (Some(2160), Some("vp09.00.50.08")), (Some(4320), Some("av01")), (Some(1080), Some("avc1.640028")), (Some(1080), Some("vp9"))].into_iter(),
        );
        assert_eq!(av1, vec![2160, 1080]);
        let only_vp9 = playable_heights([(Some(1440), Some("vp9")), (Some(720), Some("vp9"))].into_iter());
        assert_eq!(only_vp9, vec![1440, 720]);
        assert!(parse_entry("TTKENTRY\tabc\tJ\tYoutube\tNA\t1\tNA\tNA\tNA").unwrap().heights.is_empty());
    }

    #[test]
    fn picks_vp9_above_1080p() {
        let f = |q: Quality| q.format_args()[1].clone();
        assert_eq!(f(Quality::Best), "bv*[height>1080][vcodec~='^vp0?9']+ba/bv*+ba/b");
        assert_eq!(
            f(Quality::Height(2160)),
            "bv*[height<=2160][height>1080][vcodec~='^vp0?9']+ba/bv*[height<=2160]+ba/b[height<=2160]/b"
        );
        assert_eq!(f(Quality::Height(720)), "bv*[height<=720]+ba/b[height<=720]/b");
    }

    #[test]
    fn parses_meta_line() {
        let m = parse_meta("TTKMETA|720|1280|avc1.4d401f|mp4a.40.2|30.0").unwrap();
        assert_eq!(m.height, Some(720));
        assert_eq!(m.vcodec.as_deref(), Some("avc1.4d401f"));
        let a = parse_meta("TTKMETA|NA|NA|none|mp4a.40.2|NA").unwrap();
        assert_eq!(a.height, None);
        assert_eq!(a.vcodec, None);
    }

    #[test]
    fn cleans_rolling_auto_subs() {
        let raw = "WEBVTT\nKind: captions\nLanguage: en\n\n00:00:00.160 --> 00:00:02.230 align:start position:0%\n \nhello<00:00:00.480><c> world</c>\n\n00:00:02.230 --> 00:00:02.240 align:start position:0%\nhello world\n \n\n00:00:02.240 --> 00:00:04.110 align:start position:0%\nhello world\nthis<00:00:02.560><c> is</c>\n";
        let clean = clean_vtt(raw).unwrap();
        assert_eq!(clean, "WEBVTT\n\n00:00:00.160 --> 00:00:02.230\nhello world\n\n00:00:02.240 --> 00:00:04.110\nthis is\n");
        assert!(clean_vtt("WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHalo\n").is_none());
        assert!(clean_vtt(&clean).is_none());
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
