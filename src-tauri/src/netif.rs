//! Kartu jaringan perangkat ini dan pengiriman paket penemuan ke jaringan lokal.
//!
//! Dipisah dari `lan.rs` supaya bisa diuji tanpa aplikasi: berisi alamat siaran tiap
//! jaringan (bukan tebakan x.y.z.255), dan pembacaan galat kirim menjadi keadaan yang
//! bisa dijelaskan ke pengguna, terutama saat sistem menahan izin jaringan lokal.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::Duration;

/// Satu alamat IPv4 perangkat ini beserta subnet mask-nya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Net {
    pub ip: Ipv4Addr,
    pub mask: Ipv4Addr,
}

impl Net {
    fn mask_bits(&self) -> u32 {
        u32::from(self.mask)
    }

    pub fn broadcast(&self) -> Ipv4Addr {
        Ipv4Addr::from(u32::from(self.ip) | !self.mask_bits())
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match ip {
            IpAddr::V4(v4) => u32::from(v4) & self.mask_bits() == u32::from(self.ip) & self.mask_bits(),
            IpAddr::V6(_) => false,
        }
    }

    /// Alamat perangkat lain di jaringan ini, untuk disapa satu per satu bila siaran
    /// tidak diteruskan router. Paling banyak 254: jaringan yang lebih besar dari /24
    /// hanya disapa di sekitar alamat sendiri.
    pub fn neighbours(&self) -> Vec<Ipv4Addr> {
        if self.ip.is_link_local() {
            return vec![];
        }
        let mask = self.mask_bits() | 0xffff_ff00;
        let ip = u32::from(self.ip);
        let (first, last) = (ip & mask, ip | !mask);
        (first + 1..last).filter(|a| *a != ip).map(Ipv4Addr::from).collect()
    }
}

/// Jaringan yang dipakai perangkat ini sekarang (Wi-Fi, kabel, hotspot). Terowongan VPN
/// dan jaringan seluler tidak ikut karena tidak mengenal siaran.
#[cfg(unix)]
pub fn local() -> Vec<Net> {
    let mut out: Vec<Net> = Vec::new();
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return guess();
    }
    let mut cur = head;
    while !cur.is_null() {
        let ifa = unsafe { &*cur };
        cur = ifa.ifa_next;
        let flags = ifa.ifa_flags as i32;
        let wanted = libc::IFF_UP | libc::IFF_BROADCAST;
        if flags & wanted != wanted || flags & libc::IFF_LOOPBACK != 0 {
            continue;
        }
        if let (Some(ip), Some(mask)) = unsafe { (ipv4(ifa.ifa_addr), ipv4_raw(ifa.ifa_netmask)) } {
            push(&mut out, Net { ip, mask });
        }
    }
    unsafe { libc::freeifaddrs(head) };
    out
}

#[cfg(not(unix))]
pub fn local() -> Vec<Net> {
    guess()
}

fn push(out: &mut Vec<Net>, net: Net) {
    // /31 dan /32 tidak punya alamat siaran.
    if !net.ip.is_unspecified() && !net.ip.is_loopback() && net.mask_bits().leading_ones() <= 30 && !out.contains(&net) {
        out.push(net);
    }
}

#[cfg(unix)]
unsafe fn ipv4(addr: *const libc::sockaddr) -> Option<Ipv4Addr> {
    if addr.is_null() || (*addr).sa_family as i32 != libc::AF_INET {
        return None;
    }
    ipv4_raw(addr)
}

/// Tanpa memeriksa jenis alamat: di macOS kolom itu bisa kosong pada subnet mask.
#[cfg(unix)]
unsafe fn ipv4_raw(addr: *const libc::sockaddr) -> Option<Ipv4Addr> {
    if addr.is_null() {
        return None;
    }
    // Hanya empat bait alamatnya: di macOS struktur subnet mask bisa lebih pendek dari sockaddr_in.
    let raw = std::ptr::read_unaligned(std::ptr::addr_of!((*(addr as *const libc::sockaddr_in)).sin_addr.s_addr));
    Some(Ipv4Addr::from(u32::from_be(raw)))
}

/// Jaringan utama menurut rute bawaan, dengan anggapan /24.
/// Tidak ada paket yang dikirim: connect() pada UDP hanya memilih rute.
fn guess() -> Vec<Net> {
    let local = UdpSocket::bind(("0.0.0.0", 0))
        .and_then(|s| s.connect(("192.0.2.1", 9)).map(|_| s))
        .and_then(|s| s.local_addr());
    let mut out = Vec::new();
    if let Ok(SocketAddr::V4(a)) = local {
        push(&mut out, Net { ip: *a.ip(), mask: Ipv4Addr::new(255, 255, 255, 0) });
    }
    out
}

/// Hasil mengirim pengumuman ke jaringan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// Paket keluar.
    Ok,
    /// Tidak tersambung ke jaringan lokal mana pun.
    NoNetwork,
    /// Ada jaringan, tetapi sistem menolak pengiriman (izin jaringan lokal atau firewall).
    Blocked,
}

/// Galat yang muncul saat sistem menahan akses ke jaringan lokal. macOS 15+ menjawab
/// "No route to host" (65) bila izin Jaringan Lokal tidak ada; Android 17+ EPERM.
pub fn is_blocked(e: &std::io::Error) -> bool {
    let codes: &[i32] = if cfg!(target_os = "macos") {
        &[1, 13, 65]
    } else if cfg!(windows) {
        &[10013]
    } else {
        &[1, 13]
    };
    e.raw_os_error().map(|c| codes.contains(&c)).unwrap_or(false)
}

/// Mengumumkan `packet` lewat siaran ke semua jaringan, dan langsung ke alamat di `direct`
/// (perangkat yang sudah pernah terlihat) untuk router yang membuang siaran.
pub fn announce(udp: &UdpSocket, packet: &[u8], port: u16, nets: &[Net], direct: &[IpAddr]) -> Reach {
    let mut results = vec![udp.send_to(packet, (Ipv4Addr::BROADCAST, port))];
    results.extend(nets.iter().map(|n| udp.send_to(packet, (n.broadcast(), port))));
    for ip in direct {
        let _ = udp.send_to(packet, (*ip, port));
    }
    judge(results.iter().map(|r| r.as_ref().map(|_| ())), !nets.is_empty())
}

fn judge<'a>(results: impl Iterator<Item = Result<(), &'a std::io::Error>>, has_network: bool) -> Reach {
    let mut blocked = false;
    for r in results {
        match r {
            Ok(()) => return Reach::Ok,
            Err(e) => blocked |= is_blocked(e),
        }
    }
    // Tanpa jaringan, macOS memberi galat yang sama dengan saat izinnya ditolak.
    if has_network && blocked { Reach::Blocked } else { Reach::NoNetwork }
}

/// Menyapa semua alamat di jaringan ini satu per satu.
pub fn sweep(udp: &UdpSocket, packet: &[u8], port: u16, nets: &[Net]) {
    for net in nets.iter().take(4) {
        for (i, ip) in net.neighbours().into_iter().enumerate() {
            let _ = udp.send_to(packet, (ip, port));
            // Jeda kecil supaya antrean kirim kartu jaringan tidak penuh.
            if i % 16 == 15 {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(ip: [u8; 4], mask: [u8; 4]) -> Net {
        Net { ip: ip.into(), mask: mask.into() }
    }

    #[test]
    fn broadcast_follows_the_real_subnet() {
        assert_eq!(net([192, 168, 1, 7], [255, 255, 255, 0]).broadcast(), Ipv4Addr::new(192, 168, 1, 255));
        // Tebakan lama (x.y.z.255) salah di kedua jaringan ini.
        assert_eq!(net([192, 168, 4, 20], [255, 255, 252, 0]).broadcast(), Ipv4Addr::new(192, 168, 7, 255));
        assert_eq!(net([172, 20, 10, 2], [255, 255, 255, 240]).broadcast(), Ipv4Addr::new(172, 20, 10, 15));
    }

    #[test]
    fn neighbours_stay_inside_the_subnet() {
        let home = net([192, 168, 1, 7], [255, 255, 255, 0]).neighbours();
        assert_eq!(home.len(), 253);
        assert!(!home.contains(&Ipv4Addr::new(192, 168, 1, 7)));
        let hotspot = net([172, 20, 10, 2], [255, 255, 255, 240]).neighbours();
        assert_eq!((hotspot.len(), hotspot[0]), (13, Ipv4Addr::new(172, 20, 10, 1)));
        let big = net([10, 1, 2, 3], [255, 0, 0, 0]).neighbours();
        assert_eq!((big.len(), big[0]), (253, Ipv4Addr::new(10, 1, 2, 1)));
        assert!(net([169, 254, 3, 3], [255, 255, 0, 0]).neighbours().is_empty());
    }

    #[test]
    fn contains_only_the_same_subnet() {
        let n = net([192, 168, 4, 20], [255, 255, 252, 0]);
        assert!(n.contains("192.168.7.9".parse().unwrap()));
        assert!(!n.contains("192.168.8.9".parse().unwrap()));
    }

    #[test]
    fn tells_blocked_from_offline() {
        let denied = std::io::Error::from_raw_os_error(if cfg!(target_os = "macos") {
            65
        } else if cfg!(windows) {
            10013
        } else {
            1
        });
        let other = std::io::Error::from(std::io::ErrorKind::AddrNotAvailable);
        assert_eq!(judge([Err(&denied), Err(&other)].into_iter(), true), Reach::Blocked);
        assert_eq!(judge([Err(&denied)].into_iter(), false), Reach::NoNetwork);
        assert_eq!(judge([Err(&other)].into_iter(), true), Reach::NoNetwork);
        // Satu jaringan saja yang bisa dipakai sudah cukup.
        assert_eq!(judge([Err(&denied), Ok(())].into_iter(), true), Reach::Ok);
    }

    #[test]
    fn local_networks_are_usable() {
        for n in local() {
            assert!(!n.ip.is_loopback());
            assert!(n.contains(IpAddr::V4(n.broadcast())));
        }
    }
}
