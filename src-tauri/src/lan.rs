//! Fitur jaringan lokal: menemukan perangkat lain yang menjalankan TontonanKu,
//! mengirim video ke perangkat itu, dan nonton bareng secara tersinkron.
//!
//! - Penemuan: siaran UDP (broadcast) kecil tiap 3 detik di port `DISCOVERY_PORT`, ditambah
//!   sapaan langsung ke perangkat yang pernah terlihat. Saat pengguna membuka daftar
//!   perangkat, seluruh alamat di jaringan juga disapa satu per satu (`search`), karena
//!   sebagian router tidak meneruskan siaran.
//! - Server HTTP kecil (tiny_http) di port `HTTP_PORT` untuk tawaran kiriman,
//!   berkas video (dengan dukungan Range agar bisa diputar langsung), dan nonton bareng.
//! - Berkas hanya bisa diambil dengan token acak yang dibuat saat video dibagikan
//!   atau saat nonton bareng dimulai. Pustaka tidak bisa dijelajahi dari luar.
//!
//! Semua mati sampai pengguna menyalakan "Berbagi di jaringan lokal" di Pengaturan.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::{now_ms, Subtitle, Video, VideoFile};
use crate::error::{AppError, AppResult};
use crate::library;
use crate::netif::{self, Net, Reach};
use crate::state::AppState;

pub const HTTP_PORT: u16 = 47390;
pub const DISCOVERY_PORT: u16 = 47391;
const APP_TAG: &str = "tontonanku";
const PROTOCOL: u32 = 1;
/// Versi fitur kirim. 2 = bisa menerima banyak video sekaligus dan koleksi.
/// Diumumkan di kolom terpisah supaya versi lama tetap saling melihat.
const SHARE_VERSION: u32 = 2;
/// Batas video dalam satu kiriman.
const MAX_SHARE_VIDEOS: usize = 500;
const PEER_TTL: Duration = Duration::from_secs(12);
const MEMBER_TTL: Duration = Duration::from_secs(6);
const SHARE_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// Jeda paling singkat antara dua sapaan ke seluruh jaringan.
const SWEEP_GAP: Duration = Duration::from_secs(6);
/// Perangkat yang alamat terakhirnya diingat.
const MAX_KNOWN: usize = 8;

pub const EVENT_PEERS: &str = "lan://peers";
pub const EVENT_STATUS: &str = "lan://status";
pub const EVENT_OFFER: &str = "lan://offer";
pub const EVENT_TRANSFER: &str = "lan://transfer";
pub const EVENT_INVITE: &str = "lan://party-invite";
pub const EVENT_PARTY_CONTROL: &str = "lan://party-control";
pub const EVENT_PARTY_MEMBERS: &str = "lan://party-members";

// ---------- Tipe data ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub ip: String,
    pub port: u16,
    pub os: String,
    /// Versi fitur kirim di perangkat itu (1 = hanya satu video per kiriman).
    pub share_version: u32,
    #[serde(skip)]
    seen: Option<Instant>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Announce {
    app: String,
    v: u32,
    id: String,
    name: String,
    port: u16,
    os: String,
    #[serde(default)]
    bye: bool,
    #[serde(default)]
    share: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SharedFile {
    /// "1080p", "audio", … untuk media; kode bahasa untuk subtitle.
    label: String,
    /// Nama berkas di perangkat pengirim (tanpa folder).
    name: String,
    size: i64,
}

/// Satu video di dalam kiriman.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfferItem {
    /// Metadata video; semua path dikosongkan.
    video: Video,
    files: Vec<SharedFile>,
    thumb: Option<SharedFile>,
    subs: Vec<SharedFile>,
    /// Bab dan bagian sponsor (berkas `.info.json` tidak ikut dikirim).
    #[serde(default)]
    marks: Option<crate::marks::Marks>,
}

/// Tawaran kiriman. Video pertama ada di kolom lama (`video`, `files`, …) supaya
/// versi lama tetap bisa menerima kiriman satu video; video berikutnya di `more`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Offer {
    offer_id: String,
    from_id: String,
    from_name: String,
    port: u16,
    token: String,
    video: Video,
    files: Vec<SharedFile>,
    thumb: Option<SharedFile>,
    subs: Vec<SharedFile>,
    #[serde(default)]
    more: Vec<OfferItem>,
    /// Nama koleksi bila yang dibagikan satu koleksi utuh.
    #[serde(default)]
    collection: Option<String>,
    #[serde(default)]
    marks: Option<crate::marks::Marks>,
}

impl Offer {
    fn first(&self) -> OfferItem {
        OfferItem { video: self.video.clone(), files: self.files.clone(), thumb: self.thumb.clone(), subs: self.subs.clone(), marks: self.marks.clone() }
    }

    fn items(&self) -> Vec<OfferItem> {
        let mut v = vec![self.first()];
        v.extend(self.more.iter().cloned());
        v
    }

    fn total_size(&self) -> i64 {
        self.items().iter().flat_map(|i| i.files.iter()).map(|f| f.size.max(0)).sum()
    }

    /// Judul singkat untuk pemberitahuan: nama koleksi, judul video, atau "N video".
    fn label(&self) -> String {
        let n = 1 + self.more.len();
        let t = match &self.collection {
            Some(c) => format!("Koleksi {c}"),
            None if n == 1 => self.video.title.clone(),
            None => format!("{} dan {} video lain", self.video.title, n - 1),
        };
        t.chars().take(300).collect()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferNotice {
    pub offer_id: String,
    pub from_name: String,
    pub title: String,
    pub size: i64,
    pub duration: f64,
    /// Semua video ini sudah ada di galeri penerima.
    pub already: bool,
    /// Jumlah video dalam kiriman.
    pub count: usize,
    /// Berapa di antaranya yang sudah ada di galeri penerima.
    pub already_count: usize,
    /// Nama koleksi bila yang dikirim satu koleksi.
    pub collection: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TransferProgress {
    pub offer_id: String,
    pub title: String,
    pub received: u64,
    pub total: u64,
    pub done: bool,
    pub error: Option<String>,
    pub video_id: Option<String>,
    /// Video ke berapa yang sedang diterima (mulai 1) dari `count`.
    pub index: usize,
    pub count: usize,
    /// Judul video yang sedang diterima.
    pub current: String,
    /// Video yang masuk galeri (termasuk yang sudah ada sebelumnya).
    pub received_count: usize,
    /// Video yang gagal diterima.
    pub failed_count: usize,
    /// Koleksi tempat video kiriman dimasukkan.
    pub collection_id: Option<i64>,
}

/// Isi video yang ditampilkan ke anggota nonton bareng.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartyVideo {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration: f64,
    pub audio_only: bool,
    pub has_thumb: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Invite {
    party_id: String,
    host_id: String,
    host_name: String,
    port: u16,
    video: PartyVideo,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InviteNotice {
    pub party_id: String,
    pub host_name: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartyState {
    pub party_id: String,
    pub host_name: String,
    pub video: PartyVideo,
    pub position: f64,
    pub paused: bool,
    pub rate: f64,
    pub members: Vec<String>,
    /// Diisi di sisi anggota: alamat untuk memutar langsung dari host.
    #[serde(default)]
    pub stream_url: Option<String>,
    #[serde(default)]
    pub thumb_url: Option<String>,
    /// Diisi di sisi anggota: video yang sama sudah ada di galeri sendiri.
    #[serde(default)]
    pub has_local: bool,
    #[serde(default)]
    token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartyControl {
    pub from_id: String,
    pub from_name: String,
    /// "play" | "pause" | "seek"
    pub action: String,
    pub position: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Member {
    id: String,
    name: String,
}

struct HostParty {
    id: String,
    token: String,
    video_id: String,
    video: PartyVideo,
    position: f64,
    paused: bool,
    rate: f64,
    set_at: Instant,
    members: HashMap<String, (String, Instant)>,
}

impl HostParty {
    fn current_position(&self) -> f64 {
        if self.paused {
            self.position
        } else {
            (self.position + self.set_at.elapsed().as_secs_f64() * self.rate).min(self.video.duration.max(self.position))
        }
    }
}

struct JoinedParty {
    id: String,
    host: SocketAddr,
    host_name: String,
}

struct ShareToken {
    video_ids: Vec<String>,
    created: Instant,
}

/// Alamat terakhir perangkat yang pernah terlihat; disapa langsung setelah aplikasi dibuka lagi.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Known {
    id: String,
    ip: IpAddr,
}

/// Menaruh perangkat ini paling depan. `false` bila tidak ada yang berubah.
fn remember(known: &mut Vec<Known>, id: &str, ip: IpAddr) -> bool {
    if known.iter().any(|k| k.id == id && k.ip == ip) {
        return false;
    }
    // Satu alamat hanya milik satu perangkat (pasang ulang membuat id baru).
    known.retain(|k| k.id != id && k.ip != ip);
    known.insert(0, Known { id: id.into(), ip });
    known.truncate(MAX_KNOWN);
    true
}

#[derive(Default)]
struct Inner {
    /// Pengguna menyalakan fitur ini (bisa belum berjalan bila port sedang dipakai).
    wanted: bool,
    running: bool,
    /// Alasan fitur belum bisa dimulai.
    error: Option<String>,
    /// Hasil pengumuman terakhir; `None` sebelum pengumuman pertama.
    reach: Option<Reach>,
    /// Pengguna sedang mencari: sapa seluruh jaringan di putaran berikutnya.
    sweep: bool,
    known: Vec<Known>,
    stop: Option<Arc<AtomicBool>>,
    device_id: String,
    name: String,
    port: u16,
    peers: HashMap<String, Peer>,
    shares: HashMap<String, ShareToken>,
    offers: HashMap<String, (Offer, IpAddr)>,
    invites: HashMap<String, (Invite, IpAddr)>,
    hosting: Option<HostParty>,
    joined: Option<JoinedParty>,
}

static LAN: OnceLock<Mutex<Inner>> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();

fn lan() -> std::sync::MutexGuard<'static, Inner> {
    LAN.get_or_init(|| Mutex::new(Inner::default())).lock().unwrap_or_else(|p| p.into_inner())
}

fn emit<S: Serialize + Clone>(event: &str, payload: S) {
    if let Some(app) = APP.get() {
        let _ = app.emit(event, payload);
    }
}

fn os_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "android") {
        "android"
    } else {
        "linux"
    }
}

/// Nama perangkat bawaan, mis. "MacBook Fajar" atau nama komputer Windows.
pub fn default_device_name() -> String {
    let name = if cfg!(target_os = "macos") {
        std::process::Command::new("scutil")
            .args(["--get", "ComputerName"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    } else if cfg!(target_os = "android") {
        // Diisi MainActivity dari nama model HP, mis. "Samsung SM-A546E".
        std::env::var("TONTONANKU_DEVICE_NAME").ok()
    } else {
        std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok()
    };
    name.filter(|n| !n.is_empty()).unwrap_or_else(|| "Perangkat TontonanKu".into())
}

pub fn clean_device_name(name: &str) -> String {
    let n: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    if n.is_empty() {
        default_device_name()
    } else {
        n
    }
}

fn st(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

// ---------- Mulai / berhenti ----------

/// Menyalakan atau mematikan fitur jaringan sesuai pengaturan.
pub fn apply(app: &AppHandle, enabled: bool, name: &str) {
    let _ = APP.set(app.clone());
    let device_id = device_id(app);
    let mut inner = lan();
    inner.device_id = device_id;
    inner.name = clean_device_name(name);
    inner.wanted = enabled;
    if enabled == inner.running {
        inner.error = None;
        return;
    }
    if enabled {
        if inner.known.is_empty() {
            inner.known = load_known(app);
        }
        let ok = try_start(&mut inner);
        drop(inner);
        emit_status();
        if !ok {
            keep_trying();
        }
    } else {
        if let Some(stop) = inner.stop.take() {
            stop.store(true, Ordering::SeqCst);
        }
        let bye = announce_packet(&inner, true);
        drop(inner);
        broadcast(&bye);
        let mut inner = lan();
        inner.running = false;
        inner.peers.clear();
        inner.hosting = None;
        inner.joined = None;
        inner.offers.clear();
        inner.invites.clear();
        inner.reach = None;
        inner.sweep = false;
        drop(inner);
        emit(EVENT_PEERS, Vec::<Peer>::new());
        emit_status();
    }
}

fn try_start(inner: &mut Inner) -> bool {
    match start(inner) {
        Ok(()) => {
            inner.running = true;
            inner.error = None;
            inner.reach = None;
            true
        }
        Err(e) => {
            log::warn!("jaringan lokal gagal dimulai: {e}");
            inner.error = Some(e.to_string());
            false
        }
    }
}

/// Port bisa masih dipegang sebentar, mis. oleh aplikasi versi lama yang belum benar-benar
/// tertutup. Dicoba terus sampai berhasil atau fiturnya dimatikan.
fn keep_trying() {
    static TRYING: AtomicBool = AtomicBool::new(false);
    if TRYING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let mut inner = lan();
            if !inner.wanted || inner.running || try_start(&mut inner) {
                // Dilepas selagi `inner` masih dikunci, supaya `apply` berikutnya bisa memulai lagi.
                TRYING.store(false, Ordering::SeqCst);
                break;
            }
        }
        emit_status();
    });
}

fn load_known(app: &AppHandle) -> Vec<Known> {
    let text = st(app).db.get_setting("lan_known").ok().flatten().unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

fn save_known(known: &[Known]) {
    if let (Some(app), Ok(text)) = (APP.get(), serde_json::to_string(known)) {
        let _ = st(app).db.set_setting("lan_known", &text);
    }
}

fn device_id(app: &AppHandle) -> String {
    let db = &st(app).db;
    if let Ok(Some(id)) = db.get_setting("device_id") {
        return id;
    }
    let id = uuid::Uuid::new_v4().to_string();
    let _ = db.set_setting("device_id", &id);
    id
}

fn start(inner: &mut Inner) -> AppResult<()> {
    let udp = UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT))
        .map_err(|e| AppError::Other(format!("Port {DISCOVERY_PORT} sedang dipakai aplikasi lain ({e}).")))?;
    let server = tiny_http::Server::http(("0.0.0.0", HTTP_PORT))
        .or_else(|_| tiny_http::Server::http(("0.0.0.0", 0)))
        .map_err(|e| AppError::Other(format!("Server jaringan tidak bisa dimulai: {e}")))?;
    let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(HTTP_PORT);
    udp.set_broadcast(true)?;
    udp.set_read_timeout(Some(Duration::from_millis(1000)))?;
    inner.port = port;
    let stop = Arc::new(AtomicBool::new(false));
    inner.stop = Some(stop.clone());

    let s1 = stop.clone();
    std::thread::spawn(move || serve(server, s1));
    std::thread::spawn(move || discovery(udp, stop));
    Ok(())
}

// ---------- Penemuan perangkat ----------

fn announce_packet(inner: &Inner, bye: bool) -> Vec<u8> {
    serde_json::to_vec(&Announce {
        app: APP_TAG.into(),
        v: PROTOCOL,
        id: inner.device_id.clone(),
        name: inner.name.clone(),
        port: inner.port,
        os: os_name().into(),
        bye,
        share: SHARE_VERSION,
    })
    .unwrap_or_default()
}

fn broadcast(packet: &[u8]) {
    if let Ok(sock) = UdpSocket::bind(("0.0.0.0", 0)) {
        let _ = sock.set_broadcast(true);
        let nets = netif::local();
        let direct = direct_targets(&lan(), &nets);
        netif::announce(&sock, packet, DISCOVERY_PORT, &nets, &direct);
    }
}

/// Alamat yang disapa langsung: perangkat yang sedang terlihat, dan yang pernah terlihat
/// selama alamatnya masih di jaringan yang sama.
fn direct_targets(inner: &Inner, nets: &[Net]) -> Vec<IpAddr> {
    let mut out: Vec<IpAddr> = inner.peers.values().filter_map(|p| p.ip.parse().ok()).collect();
    out.extend(inner.known.iter().map(|k| k.ip).filter(|ip| nets.iter().any(|n| n.contains(*ip))));
    out.sort();
    out.dedup();
    out
}

/// Pengguna membuka daftar perangkat atau menekan "Cari lagi".
pub fn search() {
    let mut inner = lan();
    if inner.running {
        inner.sweep = true;
    }
}

fn peers_list(inner: &Inner) -> Vec<Peer> {
    let mut v: Vec<Peer> = inner.peers.values().cloned().collect();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

fn discovery(udp: UdpSocket, stop: Arc<AtomicBool>) {
    let mut last_sent: Option<Instant> = None;
    let mut last_sweep: Option<Instant> = None;
    let mut buf = [0u8; 2048];
    while !stop.load(Ordering::SeqCst) {
        let due = |last: Option<Instant>, gap: Duration| last.map(|t| t.elapsed() >= gap).unwrap_or(true);
        if due(last_sent, Duration::from_secs(3)) {
            let nets = netif::local();
            let (packet, direct) = {
                let inner = lan();
                (announce_packet(&inner, false), direct_targets(&inner, &nets))
            };
            let reach = netif::announce(&udp, &packet, DISCOVERY_PORT, &nets, &direct);
            last_sent = Some(Instant::now());
            let news = lan().reach.replace(reach) != Some(reach);
            if news {
                if reach != Reach::Ok {
                    log::warn!("pengumuman jaringan lokal: {reach:?}");
                }
                emit_status();
            }
        }
        if due(last_sweep, SWEEP_GAP) && std::mem::take(&mut lan().sweep) {
            let packet = announce_packet(&lan(), false);
            netif::sweep(&udp, &packet, DISCOVERY_PORT, &netif::local());
            last_sweep = Some(Instant::now());
        }
        let mut changed = false;
        let mut known = None;
        if let Ok((n, from)) = udp.recv_from(&mut buf) {
            if let Ok(a) = serde_json::from_slice::<Announce>(&buf[..n]) {
                let mut inner = lan();
                if a.app == APP_TAG && a.v == PROTOCOL && a.id != inner.device_id {
                    if a.bye {
                        changed = inner.peers.remove(&a.id).is_some();
                    } else {
                        let peer = Peer {
                            id: a.id.clone(),
                            name: clean_device_name(&a.name),
                            ip: from.ip().to_string(),
                            port: a.port,
                            os: a.os.chars().take(12).collect(),
                            share_version: a.share.max(1),
                            seen: Some(Instant::now()),
                        };
                        let is_new = !inner.peers.contains_key(&a.id);
                        changed = inner
                            .peers
                            .get(&a.id)
                            .map(|p| p.name != peer.name || p.ip != peer.ip || p.port != peer.port || p.share_version != peer.share_version)
                            .unwrap_or(true);
                        inner.peers.insert(a.id.clone(), peer);
                        if remember(&mut inner.known, &a.id, from.ip()) {
                            known = Some(inner.known.clone());
                        }
                        if is_new {
                            // Balas langsung supaya perangkat baru segera melihat kita.
                            let packet = announce_packet(&inner, false);
                            let _ = udp.send_to(&packet, (from.ip(), DISCOVERY_PORT));
                        }
                    }
                }
            }
        }
        if let Some(known) = known {
            save_known(&known);
        }
        let mut inner = lan();
        let before = inner.peers.len();
        inner.peers.retain(|_, p| p.seen.map(|s| s.elapsed() < PEER_TTL).unwrap_or(false));
        changed |= inner.peers.len() != before;
        // Anggota nonton bareng yang berhenti bertanya dianggap keluar.
        let mut members_changed = false;
        if let Some(h) = inner.hosting.as_mut() {
            let n = h.members.len();
            h.members.retain(|_, (_, seen)| seen.elapsed() < MEMBER_TTL);
            members_changed = h.members.len() != n;
        }
        inner.shares.retain(|_, s| s.created.elapsed() < SHARE_TTL);
        let peers = peers_list(&inner);
        let members = member_names(&inner);
        drop(inner);
        if changed {
            emit(EVENT_PEERS, peers);
        }
        if members_changed {
            emit(EVENT_PARTY_MEMBERS, members);
        }
    }
}

fn peer_addr(peer_id: &str) -> AppResult<SocketAddr> {
    let inner = lan();
    if !inner.running {
        return Err(AppError::Other("Nyalakan dulu \"Berbagi di jaringan lokal\" di Pengaturan.".into()));
    }
    let p = inner
        .peers
        .get(peer_id)
        .ok_or_else(|| AppError::Other("Perangkat itu tidak terlihat lagi di jaringan.".into()))?;
    let ip: IpAddr = p.ip.parse().map_err(|_| AppError::Other("Alamat perangkat tidak valid.".into()))?;
    Ok(SocketAddr::new(ip, p.port))
}

// ---------- Klien HTTP kecil ----------

fn unreachable(e: impl std::fmt::Display) -> AppError {
    AppError::Other(format!(
        "Perangkat lain tidak menjawab ({e}). Pastikan TontonanKu terbuka di sana dan firewall mengizinkannya."
    ))
}

/// Gagal tersambung: bila sistem yang menahan (bukan perangkatnya yang diam), sebutkan izinnya.
fn connect_error(e: std::io::Error) -> AppError {
    if !netif::is_blocked(&e) {
        return unreachable(e);
    }
    AppError::Other(if cfg!(target_os = "macos") {
        format!(
            "Perangkat itu tidak terjangkau dari Mac ini ({e}). Pastikan TontonanKu terbuka di sana. Bila sudah, matikan lalu nyalakan TontonanKu di Pengaturan Sistem > Privasi & Keamanan > Jaringan Lokal."
        )
    } else if cfg!(target_os = "android") {
        format!("Android menahan sambungan ke perangkat itu ({e}). Izinkan \"Perangkat di sekitar\" untuk TontonanKu di Pengaturan HP.")
    } else {
        format!("Sistem menahan sambungan ke perangkat itu ({e}). Izinkan TontonanKu di firewall.")
    })
}

/// Membaca status dan header respons; sisanya dibiarkan di `stream`.
fn read_head(stream: &mut TcpStream) -> AppResult<(u16, HashMap<String, String>, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        let n = stream.read(&mut chunk).map_err(unreachable)?;
        if n == 0 {
            return Err(unreachable("koneksi ditutup"));
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > 64 * 1024 {
            return Err(unreachable("header terlalu besar"));
        }
    };
    let head = String::from_utf8_lossy(&buf[..end]).into_owned();
    let rest = buf[end + 4..].to_vec();
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| unreachable("respons tidak dikenal"))?;
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    Ok((status, headers, rest))
}

fn send_request(addr: SocketAddr, method: &str, path: &str, body: Option<&[u8]>, timeout: Duration) -> AppResult<TcpStream> {
    let mut stream = TcpStream::connect_timeout(&addr, timeout.min(Duration::from_secs(5))).map_err(connect_error)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let body = body.unwrap_or(&[]);
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).map_err(unreachable)?;
    stream.write_all(body).map_err(unreachable)?;
    Ok(stream)
}

fn request(addr: SocketAddr, method: &str, path: &str, body: Option<&[u8]>, timeout: Duration) -> AppResult<(u16, Vec<u8>)> {
    let mut stream = send_request(addr, method, path, body, timeout)?;
    let (status, _, mut rest) = read_head(&mut stream)?;
    let mut limited = (&mut stream).take(4 * 1024 * 1024);
    limited.read_to_end(&mut rest).map_err(unreachable)?;
    Ok((status, rest))
}

fn post_json<T: Serialize>(addr: SocketAddr, path: &str, body: &T) -> AppResult<(u16, Vec<u8>)> {
    let bytes = serde_json::to_vec(body).map_err(|e| AppError::Other(e.to_string()))?;
    request(addr, "POST", path, Some(&bytes), Duration::from_secs(8))
}

/// Mengunduh `path` dari perangkat lain ke `dest`. `progress(bytes)` dipanggil berkala.
fn download(addr: SocketAddr, path: &str, dest: &Path, mut progress: impl FnMut(u64)) -> AppResult<u64> {
    let mut stream = send_request(addr, "GET", path, None, Duration::from_secs(30))?;
    let (status, headers, rest) = read_head(&mut stream)?;
    if status != 200 {
        return Err(AppError::Other(format!("Pengirim menolak berkas (kode {status}). Mungkin tautannya sudah kedaluwarsa.")));
    }
    let expected: Option<u64> = headers.get("content-length").and_then(|v| v.parse().ok());
    let tmp = dest.with_extension("ttkpart");
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(&rest)?;
    let mut total = rest.len() as u64;
    let mut buf = vec![0u8; 256 * 1024];
    let mut last = Instant::now();
    loop {
        let n = match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(unreachable(e));
            }
        };
        file.write_all(&buf[..n])?;
        total += n as u64;
        if last.elapsed() > Duration::from_millis(250) {
            progress(total);
            last = Instant::now();
        }
    }
    drop(file);
    if expected.map(|e| e != total).unwrap_or(false) {
        let _ = std::fs::remove_file(&tmp);
        return Err(AppError::Other("Kiriman terputus sebelum selesai. Coba lagi.".into()));
    }
    std::fs::rename(&tmp, dest)?;
    progress(total);
    Ok(total)
}

// ---------- Server HTTP ----------

fn json_response<T: Serialize>(code: u16, body: &T) -> tiny_http::Response<std::io::Cursor<Vec<u8>>> {
    let bytes = serde_json::to_vec(body).unwrap_or_default();
    tiny_http::Response::from_data(bytes)
        .with_status_code(code)
        .with_header(tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).unwrap())
}

fn read_json<T: for<'de> Deserialize<'de>>(req: &mut tiny_http::Request) -> Option<T> {
    let mut body = Vec::new();
    req.as_reader().take(256 * 1024).read_to_end(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

fn serve(server: tiny_http::Server, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::SeqCst) {
        match server.recv_timeout(Duration::from_millis(500)) {
            Ok(Some(req)) => {
                std::thread::spawn(move || handle(req));
            }
            Ok(None) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("mp4") | Some("m4v") | Some("mov") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        Some("m4a") => "audio/mp4",
        Some("mp3") => "audio/mpeg",
        Some("opus") | Some("ogg") => "audio/ogg",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("png") => "image/png",
        Some("vtt") => "text/vtt",
        _ => "application/octet-stream",
    }
}

/// Mengirim berkas, mendukung permintaan Range (dipakai pemutar video untuk melompat).
fn serve_file(req: tiny_http::Request, path: &Path) {
    let Ok(mut file) = std::fs::File::open(path) else {
        let _ = req.respond(json_response(404, &"berkas tidak ada"));
        return;
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let range = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .and_then(|h| parse_range(h.value.as_str(), len));
    let mut headers = vec![
        tiny_http::Header::from_bytes(&b"Content-Type"[..], content_type(path).as_bytes()).unwrap(),
        tiny_http::Header::from_bytes(&b"Accept-Ranges"[..], &b"bytes"[..]).unwrap(),
    ];
    match range {
        Some((start, end)) => {
            let count = end - start + 1;
            if file.seek(SeekFrom::Start(start)).is_err() {
                let _ = req.respond(json_response(416, &"range"));
                return;
            }
            headers.push(
                tiny_http::Header::from_bytes(&b"Content-Range"[..], format!("bytes {start}-{end}/{len}").as_bytes()).unwrap(),
            );
            // Tanpa "chunked": pemutar video butuh Content-Length yang pasti.
            let resp = tiny_http::Response::new(tiny_http::StatusCode(206), headers, file.take(count), Some(count as usize), None)
                .with_chunked_threshold(usize::MAX);
            let _ = req.respond(resp);
        }
        None => {
            let resp = tiny_http::Response::new(tiny_http::StatusCode(200), headers, file, Some(len as usize), None)
                .with_chunked_threshold(usize::MAX);
            let _ = req.respond(resp);
        }
    }
}

/// "bytes=100-" / "bytes=100-199" / "bytes=-500" → (awal, akhir) inklusif.
pub fn parse_range(value: &str, len: u64) -> Option<(u64, u64)> {
    if len == 0 {
        return None;
    }
    let spec = value.trim().strip_prefix("bytes=")?.split(',').next()?.trim();
    let (a, b) = spec.split_once('-')?;
    let (start, end) = match (a.trim(), b.trim()) {
        ("", suffix) => {
            let n: u64 = suffix.parse().ok()?;
            (len.saturating_sub(n), len - 1)
        }
        (s, "") => (s.parse().ok()?, len - 1),
        (s, e) => (s.parse().ok()?, e.parse::<u64>().ok()?.min(len - 1)),
    };
    (start <= end && start < len).then_some((start, end))
}

fn handle(mut req: tiny_http::Request) {
    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or("").to_string();
    let query = url.split_once('?').map(|(_, q)| q.to_string()).unwrap_or_default();
    let remote = req.remote_addr().map(|a| a.ip());
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let method = req.method().as_str().to_string();

    match (method.as_str(), segs.as_slice()) {
        ("GET", ["ttk", "hello"]) => {
            let inner = lan();
            let body = serde_json::json!({ "id": inner.device_id, "name": inner.name, "version": env!("CARGO_PKG_VERSION") });
            drop(inner);
            let _ = req.respond(json_response(200, &body));
        }
        ("POST", ["ttk", "offer"]) => {
            let Some(offer) = read_json::<Offer>(&mut req) else {
                let _ = req.respond(json_response(400, &"tawaran tidak valid"));
                return;
            };
            let Some(ip) = remote else { return };
            if offer.more.len() + 1 > MAX_SHARE_VIDEOS {
                let _ = req.respond(json_response(413, &"terlalu banyak video"));
                return;
            }
            let items = offer.items();
            let already_count = APP
                .get()
                .map(|a| items.iter().filter(|i| st(a).db.video_exists(&i.video.id).unwrap_or(false)).count())
                .unwrap_or(0);
            let notice = OfferNotice {
                offer_id: offer.offer_id.clone(),
                from_name: clean_device_name(&offer.from_name),
                title: offer.label(),
                size: offer.total_size(),
                duration: items.iter().map(|i| i.video.duration.max(0.0)).sum(),
                already: already_count == items.len(),
                count: items.len(),
                already_count,
                collection: offer.collection.as_ref().map(|c| c.trim().chars().take(100).collect()),
            };
            lan().offers.insert(offer.offer_id.clone(), (offer, ip));
            emit(EVENT_OFFER, notice);
            let _ = req.respond(json_response(200, &"ok"));
        }
        ("GET", ["ttk", "f", token, kind, label]) => {
            let file = shared_file(token, 0, kind, label);
            match file {
                Some(p) => serve_file(req, &p),
                None => {
                    let _ = req.respond(json_response(404, &"tidak ada"));
                }
            }
        }
        ("GET", ["ttk", "f", token, index, kind, label]) => {
            let file = index.parse::<usize>().ok().and_then(|i| shared_file(token, i, kind, label));
            match file {
                Some(p) => serve_file(req, &p),
                None => {
                    let _ = req.respond(json_response(404, &"tidak ada"));
                }
            }
        }
        ("POST", ["ttk", "party", "invite"]) => {
            let Some(invite) = read_json::<Invite>(&mut req) else {
                let _ = req.respond(json_response(400, &"undangan tidak valid"));
                return;
            };
            let Some(ip) = remote else { return };
            let notice = InviteNotice {
                party_id: invite.party_id.clone(),
                host_name: clean_device_name(&invite.host_name),
                title: invite.video.title.chars().take(300).collect(),
            };
            lan().invites.insert(invite.party_id.clone(), (invite, ip));
            emit(EVENT_INVITE, notice);
            let _ = req.respond(json_response(200, &"ok"));
        }
        ("GET", ["ttk", "party", pid, "state"]) => {
            let member = query.split('&').find_map(|kv| kv.strip_prefix("member=")).map(String::from);
            let mut inner = lan();
            let host_name = inner.name.clone();
            let Some(h) = inner.hosting.as_mut().filter(|h| h.id == *pid) else {
                drop(inner);
                let _ = req.respond(json_response(404, &"selesai"));
                return;
            };
            let mut joined_now = false;
            if let Some(m) = member {
                if let Some(entry) = h.members.get_mut(&m) {
                    entry.1 = Instant::now();
                } else {
                    joined_now = true;
                }
            }
            let state = PartyState {
                party_id: h.id.clone(),
                host_name,
                video: h.video.clone(),
                position: h.current_position(),
                paused: h.paused,
                rate: h.rate,
                members: h.members.values().map(|(n, _)| n.clone()).collect(),
                stream_url: None,
                thumb_url: None,
                has_local: false,
                token: h.token.clone(),
            };
            drop(inner);
            let _ = req.respond(json_response(if joined_now { 409 } else { 200 }, &state));
        }
        ("POST", ["ttk", "party", pid, "join"]) => {
            let Some(m) = read_json::<Member>(&mut req) else { return };
            let mut inner = lan();
            let ok = if let Some(h) = inner.hosting.as_mut().filter(|h| h.id == *pid) {
                h.members.insert(m.id.clone(), (clean_device_name(&m.name), Instant::now()));
                true
            } else {
                false
            };
            let members = member_names(&inner);
            drop(inner);
            if ok {
                emit(EVENT_PARTY_MEMBERS, members);
            }
            let _ = req.respond(json_response(if ok { 200 } else { 404 }, &"ok"));
        }
        ("POST", ["ttk", "party", pid, "leave"]) => {
            let Some(m) = read_json::<Member>(&mut req) else { return };
            let mut inner = lan();
            if let Some(h) = inner.hosting.as_mut().filter(|h| h.id == *pid) {
                h.members.remove(&m.id);
            }
            let members = member_names(&inner);
            drop(inner);
            emit(EVENT_PARTY_MEMBERS, members);
            let _ = req.respond(json_response(200, &"ok"));
        }
        ("POST", ["ttk", "party", pid, "control"]) => {
            let Some(c) = read_json::<PartyControl>(&mut req) else { return };
            let mut inner = lan();
            let ok = if let Some(h) = inner.hosting.as_mut().filter(|h| h.id == *pid && h.members.contains_key(&c.from_id)) {
                match c.action.as_str() {
                    "play" => h.paused = false,
                    "pause" => h.paused = true,
                    _ => {}
                }
                h.position = c.position.max(0.0);
                h.set_at = Instant::now();
                true
            } else {
                false
            };
            drop(inner);
            if ok {
                emit(EVENT_PARTY_CONTROL, PartyControl { from_name: clean_device_name(&c.from_name), ..c });
            }
            let _ = req.respond(json_response(if ok { 200 } else { 404 }, &"ok"));
        }
        ("GET", ["ttk", "p", pid, token, kind, video_id]) => {
            let file = party_file(pid, token, kind, video_id);
            match file {
                Some(p) => serve_file(req, &p),
                None => {
                    let _ = req.respond(json_response(404, &"tidak ada"));
                }
            }
        }
        _ => {
            let _ = req.respond(json_response(404, &"tidak dikenal"));
        }
    }
}

fn member_names(inner: &Inner) -> Vec<String> {
    let mut v: Vec<String> = inner.hosting.as_ref().map(|h| h.members.values().map(|(n, _)| n.clone()).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Berkas milik video ke-`index` dalam kiriman dengan `token`.
fn shared_file(token: &str, index: usize, kind: &str, label: &str) -> Option<PathBuf> {
    let video_id = lan().shares.get(token)?.video_ids.get(index)?.clone();
    let app = APP.get()?;
    let video = st(app).db.get_video(&video_id).ok()?;
    let path = match kind {
        "media" => video.files.iter().find(|f| f.label == label).map(|f| f.file_path.clone()).or_else(|| {
            (VideoFile::label_for(video.height, video.audio_only) == label).then(|| video.file_path.clone())
        })?,
        "thumb" => video.thumbnail_path.clone()?,
        "sub" => video.subtitles.iter().find(|s| s.lang == label)?.path.clone(),
        _ => return None,
    };
    Some(PathBuf::from(path))
}

fn party_file(pid: &str, token: &str, kind: &str, video_id: &str) -> Option<PathBuf> {
    {
        let inner = lan();
        let h = inner.hosting.as_ref()?;
        if h.id != pid || h.token != token || h.video_id != video_id {
            return None;
        }
    }
    let app = APP.get()?;
    let video = st(app).db.get_video(video_id).ok()?;
    match kind {
        "media" => Some(PathBuf::from(video.file_path)),
        "thumb" => video.thumbnail_path.map(PathBuf::from),
        _ => None,
    }
}

// ---------- Kirim video ----------

fn file_name(p: &str) -> String {
    Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Salinan metadata video tanpa path lokal.
fn public_video(v: &Video) -> Video {
    let mut v = v.clone();
    v.file_path = String::new();
    v.thumbnail_path = None;
    v.subtitles = vec![];
    v.files = vec![];
    v.collection_ids = vec![];
    v.last_position = 0.0;
    v.last_played_at = None;
    v.favorite = false;
    v
}

/// Berkas video di disk yang bisa dikirim. `None` bila tidak ada satu pun berkasnya.
fn offer_item(video: &Video) -> Option<OfferItem> {
    let mut files: Vec<SharedFile> = video
        .files
        .iter()
        .filter(|f| Path::new(&f.file_path).exists())
        .map(|f| SharedFile { label: f.label.clone(), name: file_name(&f.file_path), size: f.filesize })
        .collect();
    if files.is_empty() && Path::new(&video.file_path).exists() {
        files.push(SharedFile {
            label: VideoFile::label_for(video.height, video.audio_only),
            name: file_name(&video.file_path),
            size: video.filesize,
        });
    }
    if files.is_empty() {
        return None;
    }
    let thumb = video
        .thumbnail_path
        .as_deref()
        .filter(|t| Path::new(t).exists())
        .map(|t| SharedFile { label: "thumb".into(), name: file_name(t), size: 0 });
    let subs = video
        .subtitles
        .iter()
        .filter(|s| Path::new(&s.path).exists())
        .map(|s| SharedFile { label: s.lang.clone(), name: file_name(&s.path), size: 0 })
        .collect();
    Some(OfferItem { video: public_video(video), files, thumb, subs, marks: None })
}

/// Hasil menawarkan kiriman.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareResult {
    /// Video yang ditawarkan.
    pub count: usize,
    /// Video yang dilewati karena berkasnya tidak ada di disk.
    pub skipped: usize,
}

/// Menawarkan satu atau beberapa video (atau satu koleksi utuh) ke perangkat lain.
/// Penerima memilih Terima atau Tolak untuk seluruh kiriman.
pub fn share(app: &AppHandle, peer_id: &str, video_ids: &[String], collection_id: Option<i64>) -> AppResult<ShareResult> {
    let addr = peer_addr(peer_id)?;
    let peer_version = lan().peers.get(peer_id).map(|p| p.share_version).unwrap_or(1);
    let db = &st(app).db;
    let (videos, collection) = match collection_id {
        Some(cid) => {
            let name = db
                .list_collections()?
                .into_iter()
                .find(|c| c.id == cid)
                .map(|c| c.name)
                .ok_or_else(|| AppError::NotFound("koleksi".into()))?;
            let q = crate::db::VideoQuery { collection_id: Some(cid), sort: crate::db::SortBy::Manual, ..Default::default() };
            (db.list_videos(&q)?, Some(name))
        }
        None => {
            let mut seen = std::collections::HashSet::new();
            let mut list = Vec::new();
            for id in video_ids {
                if seen.insert(id.clone()) {
                    list.push(db.get_video(id)?);
                }
            }
            (list, None)
        }
    };
    if videos.is_empty() {
        return Err(AppError::Other(match collection {
            Some(_) => "Koleksi ini masih kosong.".into(),
            None => "Pilih minimal satu video.".into(),
        }));
    }
    if videos.len() > MAX_SHARE_VIDEOS {
        return Err(AppError::Other(format!("Paling banyak {MAX_SHARE_VIDEOS} video dalam satu kiriman.")));
    }
    let mut items: Vec<OfferItem> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for v in &videos {
        if let Some(mut item) = offer_item(v) {
            item.marks = crate::marks::get(app, &v.id).ok();
            ids.push(v.id.clone());
            items.push(item);
        }
    }
    let skipped = videos.len() - items.len();
    if items.is_empty() {
        return Err(AppError::NotFound("berkas video di disk".into()));
    }
    if (items.len() > 1 || collection.is_some()) && peer_version < 2 {
        return Err(AppError::Other(
            "Perangkat itu memakai TontonanKu versi lama yang hanya bisa menerima satu video per kiriman. Perbarui TontonanKu di sana dulu.".into(),
        ));
    }
    let token = uuid::Uuid::new_v4().simple().to_string();
    let (from_id, from_name, port) = {
        let mut inner = lan();
        inner.shares.insert(token.clone(), ShareToken { video_ids: ids, created: Instant::now() });
        (inner.device_id.clone(), inner.name.clone(), inner.port)
    };
    let count = items.len();
    let mut rest = items.into_iter();
    let first = rest.next().expect("minimal satu video");
    let offer = Offer {
        offer_id: uuid::Uuid::new_v4().to_string(),
        from_id,
        from_name,
        port,
        token,
        video: first.video,
        files: first.files,
        thumb: first.thumb,
        subs: first.subs,
        marks: first.marks,
        more: rest.collect(),
        collection,
    };
    let (status, _) = post_json(addr, "/ttk/offer", &offer)?;
    if status != 200 {
        return Err(AppError::Other(format!("Perangkat itu menolak kiriman (kode {status}).")));
    }
    Ok(ShareResult { count, skipped })
}

pub fn decline_offer(offer_id: &str) {
    lan().offers.remove(offer_id);
}

fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let safe = crate::manage::safe_file_name(name);
    let first = dir.join(&safe);
    if !first.exists() {
        return first;
    }
    let p = Path::new(&safe);
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap_or(first)
}

/// Menerima kiriman: berkas diunduh dari pengirim lalu masuk galeri.
pub fn accept_offer(app: &AppHandle, offer_id: &str) -> AppResult<()> {
    let (offer, ip) = lan()
        .offers
        .remove(offer_id)
        .ok_or_else(|| AppError::NotFound("kiriman (mungkin sudah diterima atau kedaluwarsa)".into()))?;
    let app = app.clone();
    std::thread::spawn(move || {
        let mut progress = TransferProgress {
            offer_id: offer.offer_id.clone(),
            title: offer.label(),
            count: offer.more.len() + 1,
            ..Default::default()
        };
        crate::background::transfer(&offer.offer_id, &progress.title, 0, 0, false);
        let result = receive_all(&app, &offer, ip, &mut progress);
        crate::background::transfer(&offer.offer_id, "", 0, 0, true);
        progress.done = true;
        match result {
            Ok(id) => {
                progress.video_id = id;
                let _ = app.emit(library::EVENT_LIBRARY_CHANGED, progress.video_id.clone().unwrap_or_default());
            }
            Err(e) => progress.error = Some(e.to_string()),
        }
        let _ = app.emit(EVENT_TRANSFER, progress);
    });
    Ok(())
}

/// Koleksi teratas dengan nama yang sama, atau koleksi baru.
fn target_collection(app: &AppHandle, name: &str) -> AppResult<i64> {
    let db = &st(app).db;
    let name = name.trim();
    let name = if name.is_empty() { "Kiriman" } else { name };
    if let Some(c) = db
        .list_collections()?
        .into_iter()
        .find(|c| c.parent_id.is_none() && c.name.trim().to_lowercase() == name.to_lowercase())
    {
        return Ok(c.id);
    }
    db.create_collection(&name.chars().take(100).collect::<String>(), None)
}

/// Menerima semua video dalam kiriman, satu per satu. Video yang gagal dilewati;
/// kiriman dianggap gagal hanya bila tidak ada satu pun yang masuk galeri.
/// Mengembalikan id video pertama yang masuk galeri.
fn receive_all(app: &AppHandle, offer: &Offer, ip: IpAddr, progress: &mut TransferProgress) -> AppResult<Option<String>> {
    let state = st(app);
    let addr = SocketAddr::new(ip, offer.port);
    let items = offer.items();
    // Ukuran total hanya dari berkas yang belum dimiliki.
    let mut total = 0u64;
    for item in &items {
        let have: Vec<String> = state.db.get_video(&item.video.id).map(|v| v.files.iter().map(|f| f.label.clone()).collect()).unwrap_or_default();
        total += item.files.iter().filter(|f| !have.contains(&f.label)).map(|f| f.size.max(0) as u64).sum::<u64>();
    }
    progress.total = total;
    let dir = PathBuf::from(state.settings().download_dir).join(format!("Kiriman dari {}", crate::manage::safe_file_name(&offer.from_name)));
    std::fs::create_dir_all(&dir)?;
    if let Ok(free) = fs4::available_space(&dir) {
        if free < total + 200 * 1024 * 1024 {
            return Err(AppError::DiskFull(match items.len() {
                1 => "Ruang penyimpanan tidak cukup untuk menerima video ini.".into(),
                n => format!("Ruang penyimpanan tidak cukup untuk menerima {n} video ini."),
            }));
        }
    }
    library::allow_dir(app, &dir);
    let collection_id = match &offer.collection {
        Some(name) => Some(target_collection(app, name)?),
        None => None,
    };
    progress.collection_id = collection_id;

    let mut first_id = None;
    let mut last_error = None;
    for (i, item) in items.iter().enumerate() {
        progress.index = i + 1;
        progress.current = item.video.title.chars().take(300).collect();
        let _ = app.emit(EVENT_TRANSFER, progress.clone());
        let result = if state.db.get_video(&item.video.id).map(|v| item.files.iter().all(|f| v.files.iter().any(|x| x.label == f.label))).unwrap_or(false) {
            // Sudah lengkap di galeri: cukup dimasukkan ke koleksi.
            Ok(item.video.id.clone())
        } else {
            receive_one(app, offer, i, item, addr, &dir, progress)
        };
        match result {
            Ok(id) => {
                if let Some(cid) = collection_id {
                    let _ = state.db.set_in_collection(cid, &id, true);
                }
                progress.received_count += 1;
                first_id.get_or_insert(id);
            }
            Err(e) => {
                log::warn!("gagal menerima {}: {e}", item.video.title);
                progress.failed_count += 1;
                last_error = Some(e);
            }
        }
    }
    match (first_id, last_error) {
        (None, Some(e)) => Err(e),
        (None, None) => Err(AppError::Other("Tidak ada video yang diterima.".into())),
        (Some(id), _) => Ok(Some(id)),
    }
}

/// Alamat berkas video ke-`index`: video pertama memakai alamat lama supaya
/// kiriman ke/dari versi lama tetap jalan.
fn item_path(token: &str, index: usize, kind: &str, label: &str) -> String {
    if index == 0 {
        format!("/ttk/f/{token}/{kind}/{}", url_part(label))
    } else {
        format!("/ttk/f/{token}/{index}/{kind}/{}", url_part(label))
    }
}

fn receive_one(
    app: &AppHandle,
    offer: &Offer,
    index: usize,
    item: &OfferItem,
    addr: SocketAddr,
    dir: &Path,
    progress: &mut TransferProgress,
) -> AppResult<String> {
    let state = st(app);
    let existing = state.db.get_video(&item.video.id).ok();
    let have: Vec<String> = existing.as_ref().map(|v| v.files.iter().map(|f| f.label.clone()).collect()).unwrap_or_default();
    let wanted: Vec<&SharedFile> = item.files.iter().filter(|f| !have.contains(&f.label)).collect();
    if wanted.is_empty() {
        return Ok(item.video.id.clone());
    }
    let token = &offer.token;
    let mut files: Vec<VideoFile> = Vec::new();
    for f in &wanted {
        let dest = unique_dest(dir, &f.name);
        let base = progress.received;
        let size = match download(addr, &item_path(token, index, "media", &f.label), &dest, |n| {
            let p = TransferProgress { received: base + n, ..progress.clone() };
            crate::background::transfer(&p.offer_id, &p.title, p.received, p.total, false);
            let _ = app.emit(EVENT_TRANSFER, p);
        }) {
            Ok(n) => n,
            Err(e) => {
                let _ = std::fs::remove_file(&dest);
                // Berkas yang sudah selesai dari video ini juga dibuang: video masuk utuh atau tidak sama sekali.
                for done in &files {
                    let _ = std::fs::remove_file(&done.file_path);
                }
                return Err(e);
            }
        };
        progress.received = base + size;
        let height = f.label.strip_suffix('p').and_then(|h| h.parse::<i64>().ok());
        files.push(VideoFile {
            label: f.label.clone(),
            width: None,
            height,
            file_path: dest.to_string_lossy().into_owned(),
            filesize: size as i64,
            vcodec: None,
            acodec: None,
            fps: None,
            created_at: now_ms(),
        });
    }
    // Thumbnail dan subtitle: kalau gagal, video tetap masuk galeri.
    let mut thumb = existing.as_ref().and_then(|v| v.thumbnail_path.clone());
    if thumb.is_none() {
        if let Some(t) = &item.thumb {
            let dest = unique_dest(dir, &t.name);
            if download(addr, &item_path(token, index, "thumb", "thumb"), &dest, |_| {}).is_ok() {
                thumb = Some(dest.to_string_lossy().into_owned());
            }
        }
    }
    let mut subs = existing.as_ref().map(|v| v.subtitles.clone()).unwrap_or_default();
    for s in &item.subs {
        if subs.iter().any(|x| x.lang == s.label) {
            continue;
        }
        let dest = unique_dest(dir, &s.name);
        if download(addr, &item_path(token, index, "sub", &s.label), &dest, |_| {}).is_ok() {
            subs.push(Subtitle { lang: s.label.clone(), path: dest.to_string_lossy().into_owned() });
        }
    }

    match existing {
        Some(_) => {
            for f in &files {
                state.db.add_file(&item.video.id, f)?;
            }
            state.db.set_subtitles(&item.video.id, &subs)?;
        }
        None => {
            let primary = files.iter().find(|f| f.label != "audio").unwrap_or(&files[0]).clone();
            let mut v = item.video.clone();
            v.file_path = primary.file_path.clone();
            v.height = primary.height.or(v.height);
            v.filesize = primary.filesize;
            v.audio_only = primary.label == "audio";
            v.thumbnail_path = thumb;
            v.subtitles = subs;
            v.files = files;
            v.downloaded_at = now_ms();
            v.last_position = 0.0;
            v.last_played_at = None;
            v.favorite = false;
            v.collection_ids = vec![];
            state.db.upsert_video(&v)?;
        }
    }
    if let (Some(m), Ok(None)) = (&item.marks, crate::marks::load(&state.db, &item.video.id)) {
        let _ = crate::marks::save(&state.db, &item.video.id, m);
    }
    Ok(item.video.id.clone())
}

/// Label aman untuk dipakai di path URL (huruf, angka, '-', '_').
fn url_part(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect()
}

// ---------- Nonton bareng: tuan rumah ----------

fn party_video(v: &Video) -> PartyVideo {
    PartyVideo {
        id: v.id.clone(),
        title: v.title.clone(),
        channel: v.channel.clone(),
        duration: v.duration,
        audio_only: v.audio_only,
        has_thumb: v.thumbnail_path.is_some(),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostInfo {
    pub party_id: String,
    pub members: Vec<String>,
    /// Perangkat yang tidak bisa diundang (tidak menjawab).
    pub failed: Vec<String>,
}

/// Memulai (atau melanjutkan) nonton bareng dan mengundang perangkat terpilih.
pub fn host_start(app: &AppHandle, video_id: &str, peer_ids: &[String], position: f64, paused: bool) -> AppResult<HostInfo> {
    let video = st(app).db.get_video(video_id)?;
    let (invite, targets) = {
        let mut inner = lan();
        if !inner.running {
            return Err(AppError::Other("Nyalakan dulu \"Berbagi di jaringan lokal\" di Pengaturan.".into()));
        }
        inner.joined = None;
        if inner.hosting.is_none() {
            inner.hosting = Some(HostParty {
                id: uuid::Uuid::new_v4().simple().to_string(),
                token: uuid::Uuid::new_v4().simple().to_string(),
                video_id: video.id.clone(),
                video: party_video(&video),
                position,
                paused,
                rate: 1.0,
                set_at: Instant::now(),
                members: HashMap::new(),
            });
        }
        let h = inner.hosting.as_ref().unwrap();
        let invite = Invite {
            party_id: h.id.clone(),
            host_id: inner.device_id.clone(),
            host_name: inner.name.clone(),
            port: inner.port,
            video: h.video.clone(),
        };
        let targets: Vec<(String, Option<SocketAddr>)> = peer_ids
            .iter()
            .map(|id| {
                let p = inner.peers.get(id);
                let name = p.map(|p| p.name.clone()).unwrap_or_else(|| id.clone());
                let addr = p.and_then(|p| p.ip.parse::<IpAddr>().ok().map(|ip| SocketAddr::new(ip, p.port)));
                (name, addr)
            })
            .collect();
        (invite, targets)
    };
    let mut failed = Vec::new();
    for (name, addr) in targets {
        let ok = addr.map(|a| post_json(a, "/ttk/party/invite", &invite).map(|(s, _)| s == 200).unwrap_or(false)).unwrap_or(false);
        if !ok {
            failed.push(name);
        }
    }
    let inner = lan();
    Ok(HostInfo { party_id: invite.party_id, members: member_names(&inner), failed })
}

/// Dipanggil pemutar tuan rumah setiap kali video, posisi, atau status putar berubah.
pub fn host_update(app: &AppHandle, video_id: &str, position: f64, paused: bool, rate: f64) -> AppResult<()> {
    let needs_video = lan().hosting.as_ref().map(|h| h.video_id != video_id).unwrap_or(false);
    let video = if needs_video { Some(party_video(&st(app).db.get_video(video_id)?)) } else { None };
    let mut inner = lan();
    if let Some(h) = inner.hosting.as_mut() {
        if let Some(v) = video {
            h.video_id = video_id.into();
            h.video = v;
        }
        h.position = position.max(0.0);
        h.paused = paused;
        h.rate = rate.clamp(0.25, 4.0);
        h.set_at = Instant::now();
    }
    Ok(())
}

pub fn host_end() {
    lan().hosting = None;
}

// ---------- Nonton bareng: anggota ----------

/// Bergabung ke nonton bareng yang mengundang perangkat ini.
pub fn join(party_id: &str) -> AppResult<()> {
    let (invite, ip, me) = {
        let inner = lan();
        let (invite, ip) = inner
            .invites
            .get(party_id)
            .cloned()
            .ok_or_else(|| AppError::NotFound("undangan nonton bareng".into()))?;
        (invite, ip, Member { id: inner.device_id.clone(), name: inner.name.clone() })
    };
    let host = SocketAddr::new(ip, invite.port);
    let (status, _) = post_json(host, &format!("/ttk/party/{party_id}/join"), &me)?;
    if status != 200 {
        lan().invites.remove(party_id);
        return Err(AppError::Other("Nonton bareng ini sudah selesai.".into()));
    }
    let mut inner = lan();
    inner.hosting = None;
    inner.joined = Some(JoinedParty { id: party_id.into(), host, host_name: clean_device_name(&invite.host_name) });
    Ok(())
}

/// Mengambil keadaan terbaru dari tuan rumah. `None` berarti nonton bareng sudah selesai.
pub fn poll(app: &AppHandle) -> AppResult<Option<PartyState>> {
    let (pid, host, host_name, me) = {
        let inner = lan();
        let Some(j) = inner.joined.as_ref() else { return Ok(None) };
        (j.id.clone(), j.host, j.host_name.clone(), Member { id: inner.device_id.clone(), name: inner.name.clone() })
    };
    let started = Instant::now();
    let (status, body) = request(host, "GET", &format!("/ttk/party/{pid}/state?member={}", url_part(&me.id)), None, Duration::from_secs(4))?;
    let rtt = started.elapsed().as_secs_f64();
    if status == 404 {
        lan().joined = None;
        return Ok(None);
    }
    if status == 409 {
        // Tuan rumah tidak mengenal kita lagi (mis. sempat terputus): gabung ulang.
        let _ = post_json(host, &format!("/ttk/party/{pid}/join"), &me);
    }
    let mut state: PartyState = serde_json::from_slice(&body).map_err(|_| unreachable("data nonton bareng tidak dikenal"))?;
    if !state.paused {
        state.position += rtt / 2.0 * state.rate;
    }
    state.host_name = host_name;
    let base = format!("http://{host}/ttk/p/{pid}/{}", state.token);
    state.stream_url = Some(format!("{base}/media/{}", url_part(&state.video.id)));
    state.thumb_url = state.video.has_thumb.then(|| format!("{base}/thumb/{}", url_part(&state.video.id)));
    state.has_local = st(app).db.video_exists(&state.video.id).unwrap_or(false);
    state.token = String::new();
    Ok(Some(state))
}

/// Anggota menekan putar/jeda/geser: diteruskan ke tuan rumah.
pub fn control(action: &str, position: f64) -> AppResult<()> {
    let (pid, host, c) = {
        let inner = lan();
        let j = inner.joined.as_ref().ok_or_else(|| AppError::Other("Kamu tidak sedang nonton bareng.".into()))?;
        (
            j.id.clone(),
            j.host,
            PartyControl { from_id: inner.device_id.clone(), from_name: inner.name.clone(), action: action.into(), position },
        )
    };
    post_json(host, &format!("/ttk/party/{pid}/control"), &c)?;
    Ok(())
}

pub fn leave() {
    let (joined, me) = {
        let mut inner = lan();
        let me = Member { id: inner.device_id.clone(), name: inner.name.clone() };
        (inner.joined.take(), me)
    };
    if let Some(j) = joined {
        let _ = post_json(j.host, &format!("/ttk/party/{}/leave", j.id), &me);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanStatus {
    pub running: bool,
    /// "off" | "failed" (belum bisa dimulai, dicoba terus) | "blocked" (sistem menahan izin
    /// jaringan lokal) | "offline" (tidak ada jaringan lokal) | "ready"
    pub state: &'static str,
    /// Penjelasan untuk "failed".
    pub error: Option<String>,
    pub os: &'static str,
    pub device_name: String,
    pub port: u16,
    pub peers: Vec<Peer>,
}

fn state_of(wanted: bool, running: bool, reach: Option<Reach>) -> &'static str {
    match (wanted, running, reach) {
        (false, ..) => "off",
        (true, false, _) => "failed",
        (true, true, Some(Reach::Blocked)) => "blocked",
        (true, true, Some(Reach::NoNetwork)) => "offline",
        (true, true, _) => "ready",
    }
}

pub fn status() -> LanStatus {
    let inner = lan();
    LanStatus {
        running: inner.running,
        state: state_of(inner.wanted, inner.running, inner.reach),
        error: inner.error.clone(),
        os: os_name(),
        device_name: inner.name.clone(),
        port: inner.port,
        peers: peers_list(&inner),
    }
}

fn emit_status() {
    emit(EVENT_STATUS, status());
}

/// Membuka tempat izin jaringan lokal di pengaturan sistem (macOS; Android lewat `android.rs`).
pub fn open_system_settings() -> AppResult<()> {
    if cfg!(target_os = "macos") {
        std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork")
            .spawn()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ranges() {
        assert_eq!(parse_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(parse_range("bytes=90-500", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=200-", 100), None);
        assert_eq!(parse_range("items=0-1", 100), None);
    }

    #[test]
    fn remembers_last_address_of_each_device() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let mut known = vec![];
        assert!(remember(&mut known, "hp", ip("192.168.1.5")));
        assert!(!remember(&mut known, "hp", ip("192.168.1.5")));
        assert!(remember(&mut known, "hp", ip("192.168.1.9")));
        assert_eq!(known, vec![Known { id: "hp".into(), ip: ip("192.168.1.9") }]);
        // Pasang ulang: id baru di alamat yang sama menggantikan yang lama.
        assert!(remember(&mut known, "hp-baru", ip("192.168.1.9")));
        assert_eq!(known.len(), 1);
        for n in 10..30 {
            remember(&mut known, &format!("d{n}"), ip(&format!("192.168.1.{n}")));
        }
        assert_eq!((known.len(), known[0].id.as_str()), (MAX_KNOWN, "d29"));
        // Hanya disapa selama masih di jaringan yang sama.
        let inner = Inner { known, ..Default::default() };
        let net = |a: [u8; 4]| Net { ip: a.into(), mask: [255, 255, 255, 0].into() };
        assert_eq!(direct_targets(&inner, &[net([192, 168, 1, 2])]).len(), MAX_KNOWN);
        assert!(direct_targets(&inner, &[net([10, 0, 0, 2])]).is_empty());
    }

    #[test]
    fn describes_state() {
        assert_eq!(state_of(false, false, None), "off");
        assert_eq!(state_of(true, false, None), "failed");
        assert_eq!(state_of(true, true, None), "ready");
        assert_eq!(state_of(true, true, Some(Reach::Ok)), "ready");
        assert_eq!(state_of(true, true, Some(Reach::Blocked)), "blocked");
        assert_eq!(state_of(true, true, Some(Reach::NoNetwork)), "offline");
    }

    #[test]
    fn host_position_advances_while_playing() {
        let mut h = HostParty {
            id: "p".into(),
            token: "t".into(),
            video_id: "v".into(),
            video: PartyVideo { id: "v".into(), title: "x".into(), channel: String::new(), duration: 100.0, audio_only: false, has_thumb: false },
            position: 10.0,
            paused: true,
            rate: 1.0,
            set_at: Instant::now() - Duration::from_secs(2),
            members: HashMap::new(),
        };
        assert_eq!(h.current_position(), 10.0);
        h.paused = false;
        assert!(h.current_position() >= 11.9);
    }

    #[test]
    fn serves_and_downloads_files_with_ranges() {
        let dir = std::env::temp_dir().join(format!("ttk-lan-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("video.mp4");
        let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&src, &data).unwrap();
        let server = tiny_http::Server::http(("127.0.0.1", 0)).unwrap();
        let addr = server.server_addr().to_ip().unwrap();
        let path = src.clone();
        std::thread::spawn(move || {
            for req in server.incoming_requests().take(3) {
                serve_file(req, &path);
            }
        });
        // Unduh utuh.
        let dest = dir.join("copy.mp4");
        let n = download(addr, "/x", &dest, |_| {}).unwrap();
        assert_eq!(n as usize, data.len());
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        // Range: 206 dengan potongan yang tepat.
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .write_all(b"GET /x HTTP/1.1\r\nHost: x\r\nRange: bytes=100-199\r\nConnection: close\r\n\r\n")
            .unwrap();
        let (status, headers, mut rest) = read_head(&mut stream).unwrap();
        stream.read_to_end(&mut rest).unwrap();
        assert_eq!(status, 206);
        assert_eq!(headers.get("content-range").map(String::as_str), Some("bytes 100-199/300000"));
        assert_eq!(rest, data[100..200].to_vec());
        // Permintaan JSON biasa lewat klien kecil.
        let (status, body) = request(addr, "GET", "/x", None, Duration::from_secs(5)).unwrap();
        assert_eq!(status, 200);
        assert_eq!(body.len(), data.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn video(id: &str, title: &str) -> Video {
        serde_json::from_value(serde_json::json!({
            "id": id, "sourceUrl": "", "title": title, "channel": "", "channelId": "", "description": "",
            "duration": 60.0, "width": null, "height": 720, "filesize": 10, "filePath": "", "thumbnailPath": null,
            "subtitles": [], "audioOnly": false, "uploadDate": null, "downloadedAt": 0, "lastPosition": 0.0,
            "lastPlayedAt": null, "favorite": false
        }))
        .unwrap()
    }

    #[test]
    fn offers_stay_compatible_with_old_versions() {
        let file = SharedFile { label: "720p".into(), name: "a.mp4".into(), size: 10 };
        let offer = Offer {
            offer_id: "o".into(),
            from_id: "f".into(),
            from_name: "Mac".into(),
            port: 1,
            token: "t".into(),
            video: video("a", "Satu"),
            files: vec![file.clone()],
            thumb: None,
            subs: vec![],
            more: vec![OfferItem { video: video("b", "Dua"), files: vec![file.clone()], thumb: None, subs: vec![], marks: None }],
            marks: None,
            collection: Some("Liburan".into()),
        };
        assert_eq!(offer.items().len(), 2);
        assert_eq!(offer.total_size(), 20);
        assert_eq!(offer.label(), "Koleksi Liburan");
        // Versi lama: hanya kolom lama, tanpa `more` dan `collection`.
        let mut old = serde_json::to_value(&offer).unwrap();
        old.as_object_mut().unwrap().remove("more");
        old.as_object_mut().unwrap().remove("collection");
        let parsed: Offer = serde_json::from_value(old).unwrap();
        assert_eq!(parsed.items().len(), 1);
        assert_eq!(parsed.label(), "Satu");
        // Video pertama memakai alamat lama.
        assert_eq!(item_path("t", 0, "media", "720p"), "/ttk/f/t/media/720p");
        assert_eq!(item_path("t", 3, "sub", "en/../x"), "/ttk/f/t/3/sub/enx");
    }

    #[test]
    fn url_parts_are_safe() {
        assert_eq!(url_part("1080p"), "1080p");
        assert_eq!(url_part("../etc"), "etc");
    }
}
