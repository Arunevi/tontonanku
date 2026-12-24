//! Bab video dan bagian yang bisa dilompati (sponsor, dll.).
//!
//! - Bab dibaca dari `.info.json` hasil unduhan, atau dari daftar waktu di deskripsi.
//! - Bagian sponsor berasal dari SponsorBlock (https://sponsor.ajay.app), basis data
//!   sukarela. Hanya empat huruf awal sidik jari ID video yang dikirim, jadi layanan itu
//!   tidak tahu persis video mana yang ditonton. Hasilnya disimpan supaya berlaku offline.

use std::path::Path;

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::db::{now_ms, Db, Video};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Jenis bagian yang dikenal (sama dengan nama kategori di SponsorBlock).
pub const CATEGORIES: &[&str] = &["sponsor", "selfpromo", "interaction", "intro", "outro", "preview", "music_offtopic"];
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub start: f64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    pub category: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Marks {
    #[serde(default)]
    pub chapters: Vec<Chapter>,
    #[serde(default)]
    pub segments: Vec<Segment>,
    /// Kapan SponsorBlock terakhir diperiksa. `None` = belum pernah.
    #[serde(default)]
    pub checked_at: Option<i64>,
}

// ---------- Bab ----------

pub fn chapters_from_info(info: &serde_json::Value) -> Vec<Chapter> {
    let list = info["chapters"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    list.iter()
        .filter_map(|c| {
            let title = c["title"].as_str()?.trim();
            Some(Chapter { start: c["start_time"].as_f64()?, title: title.chars().take(200).collect() })
        })
        .filter(|c| !c.title.is_empty() && !c.title.starts_with("<Untitled Chapter"))
        .collect()
}

/// "1:02:03" atau "4:05" → detik.
fn parse_time(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.split(':').collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|p| p.is_empty() || p.len() > 2 || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let n: Vec<u32> = parts.iter().filter_map(|p| p.parse().ok()).collect();
    if n.iter().skip(1).any(|x| *x > 59) {
        return None;
    }
    Some(n.iter().fold(0u32, |a, x| a * 60 + x) as f64)
}

/// Bab dari daftar waktu di deskripsi, dengan aturan YouTube: minimal tiga, mulai dari
/// 0:00, dan berurutan. Dipakai untuk video tanpa `.info.json` (mis. kiriman perangkat lain).
pub fn chapters_from_description(text: &str, duration: f64) -> Vec<Chapter> {
    let mut out: Vec<Chapter> = Vec::new();
    for line in text.lines() {
        let trim = |s: &str| s.trim_matches(|c: char| c.is_whitespace() || "-–—|:•*()[]".contains(c)).to_string();
        let clean = trim(line);
        let mut words = clean.split_whitespace();
        let Some(first) = words.next() else { continue };
        let strip = |w: &str| w.trim_matches(|c: char| "()[]-–—|".contains(c)).to_string();
        let Some(start) = parse_time(&strip(first)) else { continue };
        let title = trim(clean.strip_prefix(first).unwrap_or(""));
        if title.is_empty() || start >= duration {
            continue;
        }
        if out.last().map(|c| c.start >= start).unwrap_or(start != 0.0) {
            // Bukan daftar bab (tidak mulai dari 0:00 atau tidak berurutan).
            if out.is_empty() {
                continue;
            }
            break;
        }
        out.push(Chapter { start, title: title.chars().take(200).collect() });
    }
    if out.len() < 3 {
        out.clear();
    }
    out
}

fn chapters_of(v: &Video) -> Vec<Chapter> {
    let found = chapters_from_info(&crate::downloader::ytdlp::read_info(Path::new(&v.file_path)));
    if found.is_empty() { chapters_from_description(&v.description, v.duration) } else { found }
}

// ---------- SponsorBlock ----------

/// ID video YouTube, atau `None` untuk situs lain dan berkas impor.
fn youtube_id(v: &Video) -> Option<&str> {
    let host = v.source_url.split("://").nth(1)?.split('/').next()?.to_ascii_lowercase();
    let youtube = host == "youtu.be" || host == "youtube.com" || host.ends_with(".youtube.com");
    let ok = v.id.len() == 11 && v.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    (youtube && ok).then_some(v.id.as_str())
}

fn hash_prefix(id: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(id.as_bytes()).iter().take(2).map(|b| format!("{b:02x}")).collect()
}

fn api_url(id: &str) -> String {
    let categories: Vec<String> = CATEGORIES.iter().map(|c| format!("%22{c}%22")).collect();
    format!(
        "https://sponsor.ajay.app/api/skipSegments/{}?categories=%5B{}%5D&actionTypes=%5B%22skip%22%5D",
        hash_prefix(id),
        categories.join(",")
    )
}

/// Jawaban berisi semua video dengan awalan sidik jari yang sama; ambil yang cocok saja.
pub fn parse_segments(text: &str, id: &str, duration: f64) -> AppResult<Vec<Segment>> {
    let bad = || AppError::Other("Jawaban SponsorBlock tidak bisa dibaca.".into());
    let json: serde_json::Value = serde_json::from_str(text).map_err(|_| bad())?;
    let videos = json.as_array().ok_or_else(bad)?;
    let mut out: Vec<Segment> = Vec::new();
    for s in videos.iter().filter(|v| v["videoID"].as_str() == Some(id)).flat_map(|v| v["segments"].as_array().cloned().unwrap_or_default()) {
        let (Some(start), Some(end), Some(category)) = (s["segment"][0].as_f64(), s["segment"][1].as_f64(), s["category"].as_str()) else { continue };
        // Durasi yang jauh berbeda berarti videonya sudah diedit sejak bagian ini ditandai.
        let marked_for = s["videoDuration"].as_f64().unwrap_or(0.0);
        let edited = marked_for > 0.0 && duration > 0.0 && (marked_for - duration).abs() > 2.0;
        if edited || end - start < 1.0 || start < 0.0 || !CATEGORIES.contains(&category) {
            continue;
        }
        out.push(Segment { start, end, category: category.into() });
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    Ok(out)
}

fn fetch_segments(id: &str, duration: f64) -> AppResult<Vec<Segment>> {
    let (status, body) = crate::net::get(&api_url(id))?;
    match status {
        200 => parse_segments(&body, id, duration),
        404 => Ok(vec![]),
        n => Err(AppError::Other(format!("SponsorBlock tidak menjawab (kode {n})."))),
    }
}

// ---------- Penyimpanan ----------

pub fn load(db: &Db, id: &str) -> AppResult<Option<Marks>> {
    let data: Option<String> = db.with(|c| Ok(c.query_row("SELECT data FROM video_marks WHERE video_id = ?1", [id], |r| r.get(0)).optional()?))?;
    Ok(data.and_then(|d| serde_json::from_str(&d).ok()))
}

pub fn save(db: &Db, id: &str, m: &Marks) -> AppResult<()> {
    let data = serde_json::to_string(m).map_err(|e| AppError::Other(e.to_string()))?;
    db.with(|c| {
        // Videonya bisa saja sudah dihapus selama SponsorBlock dihubungi.
        c.execute(
            "INSERT INTO video_marks(video_id, data) SELECT id, ?2 FROM videos WHERE id = ?1
             ON CONFLICT(video_id) DO UPDATE SET data = excluded.data",
            params![id, data],
        )?;
        Ok(())
    })
}

/// Sudah waktunya memeriksa SponsorBlock lagi? Video baru sering belum ditandai, jadi
/// hasil kosong diperiksa lebih sering.
fn stale(m: &Marks, now: i64) -> bool {
    match m.checked_at {
        None => true,
        Some(t) => now - t > if m.segments.is_empty() { DAY_MS } else { 14 * DAY_MS },
    }
}

/// Bab dan bagian yang tersimpan. Bab dicari sekali, saat pertama dibutuhkan.
pub fn get(app: &AppHandle, id: &str) -> AppResult<Marks> {
    let db = &app.state::<AppState>().db;
    if let Some(m) = load(db, id)? {
        return Ok(m);
    }
    let m = Marks { chapters: chapters_of(&db.get_video(id)?), ..Default::default() };
    save(db, id, &m)?;
    Ok(m)
}

/// Memeriksa SponsorBlock bila perlu, lalu mengembalikan hasil terbaru. Tidak menghubungi
/// siapa pun bila pengguna mematikan semua jenis lompatan.
pub fn refresh(app: &AppHandle, id: &str) -> AppResult<Marks> {
    let st = app.state::<AppState>();
    let mut m = get(app, id)?;
    if st.settings().skip_segments.is_empty() || !stale(&m, now_ms()) {
        return Ok(m);
    }
    let v = st.db.get_video(id)?;
    let Some(yt) = youtube_id(&v) else { return Ok(m) };
    m.segments = fetch_segments(yt, v.duration)?;
    m.checked_at = Some(now_ms());
    save(&st.db, id, &m)?;
    Ok(m)
}

/// Setelah unduhan selesai: simpan bab dan bagian sponsor supaya langsung berlaku offline.
pub fn prefetch(app: &AppHandle, id: &str) {
    let (app, id) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = refresh(&app, &id) {
            log::info!("bagian sponsor {id} belum terbaca: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_chapters() {
        let info = serde_json::json!({ "chapters": [
            { "start_time": 0.0, "end_time": 10.0, "title": "Pembuka" },
            { "start_time": 10.0, "end_time": 20.0, "title": "<Untitled Chapter 1>" },
            { "start_time": 20.5, "end_time": 30.0, "title": " Isi " },
        ]});
        let c = chapters_from_info(&info);
        assert_eq!(c.len(), 2);
        assert_eq!(c[1], Chapter { start: 20.5, title: "Isi".into() });
        assert!(chapters_from_info(&serde_json::Value::Null).is_empty());
    }

    #[test]
    fn reads_chapters_from_description() {
        let d = "Selamat datang!\n\n0:00 Pembuka\n(1:30) Bahan-bahan\n12:05 - Memasak: tahap 1\n1:00:00 | Penutup\n\nIkuti kami jam 7:30 malam";
        let c = chapters_from_description(d, 4000.0);
        assert_eq!(c.iter().map(|c| c.start).collect::<Vec<_>>(), [0.0, 90.0, 725.0, 3600.0]);
        assert_eq!(c[1].title, "Bahan-bahan");
        assert_eq!(c[2].title, "Memasak: tahap 1");
        // Tidak mulai dari 0:00, terlalu sedikit, atau di luar durasi: bukan daftar bab.
        assert!(chapters_from_description("1:00 A\n2:00 B\n3:00 C", 600.0).is_empty());
        assert!(chapters_from_description("0:00 A\n2:00 B", 600.0).is_empty());
        assert!(chapters_from_description("0:00 A\n2:00 B\n3:00 C", 150.0).is_empty());
        assert!(chapters_from_description("0:00 A\n0:75 B\n3:00 C", 600.0).is_empty());
    }

    #[test]
    fn parses_sponsorblock() {
        let body = r#"[
            {"videoID":"lain_video1","segments":[{"segment":[1,30],"category":"sponsor","videoDuration":100}]},
            {"videoID":"dQw4w9WgXcQ","segments":[
                {"segment":[50.5,80],"category":"sponsor","videoDuration":212.1},
                {"segment":[0,5],"category":"intro","videoDuration":0},
                {"segment":[90,120],"category":"sponsor","videoDuration":300},
                {"segment":[130,130.2],"category":"sponsor","videoDuration":212},
                {"segment":[140,150],"category":"aneh","videoDuration":212}
            ]}]"#;
        let s = parse_segments(body, "dQw4w9WgXcQ", 212.0).unwrap();
        assert_eq!(s.iter().map(|s| (s.start, s.category.as_str())).collect::<Vec<_>>(), [(0.0, "intro"), (50.5, "sponsor")]);
        assert!(parse_segments("Not Found", "x", 1.0).is_err());
    }

    #[test]
    fn sends_only_a_hash_prefix() {
        // sha256("dQw4w9WgXcQ") = 5b9c…
        let url = api_url("dQw4w9WgXcQ");
        assert!(!url.contains("dQw4w9WgXcQ"));
        assert!(url.contains(&format!("/skipSegments/{}?", hash_prefix("dQw4w9WgXcQ"))));
        assert_eq!(hash_prefix("dQw4w9WgXcQ").len(), 4);
        assert!(url.contains("%22sponsor%22"));
    }

    #[test]
    fn checks_again_after_a_while() {
        let seg = Segment { start: 0.0, end: 5.0, category: "sponsor".into() };
        assert!(stale(&Marks::default(), 0));
        let empty = Marks { checked_at: Some(0), ..Default::default() };
        assert!(!stale(&empty, DAY_MS / 2));
        assert!(stale(&empty, DAY_MS * 2));
        let full = Marks { checked_at: Some(0), segments: vec![seg], ..Default::default() };
        assert!(!stale(&full, DAY_MS * 2));
    }
}
