//! Namen per mDNS (Bonjour/Avahi): „Wie heißt 192.168.1.20?“ als PTR-Abfrage auf
//! `20.1.168.192.in-addr.arpa`.
//!
//! Die Abfrage geht von einem beliebigen Port aus, einmal an die mDNS-Gruppe 224.0.0.251:5353
//! und einmal direkt an jedes Gerät. Geräte antworten auf solche „Legacy-Unicast“-Anfragen
//! direkt an unseren Port – ohne Sonderrechte und ohne Port 5353 zu belegen.

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::os::fd::AsRawFd;
use std::time::Instant;

use super::wire;

const MDNS: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(224, 0, 0, 251), 5353);
const TYPE_PTR: u16 = 12;
/// Klasse IN mit gesetztem „unicast response“-Bit.
const CLASS_IN_QU: u16 = 0x8001;
/// So viele Fragen passen bequem in ein Paket.
const PER_PACKET: usize = 24;

fn reverse_labels(ip: Ipv4Addr) -> Vec<Vec<u8>> {
    let o = ip.octets();
    let mut v: Vec<Vec<u8>> = o.iter().rev().map(|b| b.to_string().into_bytes()).collect();
    v.push(b"in-addr".to_vec());
    v.push(b"arpa".to_vec());
    v
}

/// Die Abfrage für mehrere Adressen.
pub fn query(ips: &[Ipv4Addr]) -> Vec<u8> {
    let mut p = wire::header(0, 0, ips.len() as u16);
    for ip in ips {
        let labels = reverse_labels(*ip);
        let refs: Vec<&[u8]> = labels.iter().map(Vec::as_slice).collect();
        wire::put_name(&mut p, &refs);
        p.extend_from_slice(&TYPE_PTR.to_be_bytes());
        p.extend_from_slice(&CLASS_IN_QU.to_be_bytes());
    }
    p
}

/// Liest aus einer Antwort alle Paare Adresse → Name (PTR-Einträge auf `….in-addr.arpa`).
pub fn parse(p: &[u8]) -> Vec<(Ipv4Addr, String)> {
    // Nur Antworten (QR-Bit), keine Fragen anderer Rechner.
    if wire::u16_at(p, 2).is_none_or(|f| f & 0x8000 == 0) {
        return Vec::new();
    }
    let Some(recs) = wire::records(p) else { return Vec::new() };
    let mut out = Vec::new();
    for r in recs {
        if r.rtype != TYPE_PTR || r.name.len() != 6 {
            continue;
        }
        let low: Vec<String> = r.name.iter().map(|l| String::from_utf8_lossy(l).to_ascii_lowercase()).collect();
        if low[4] != "in-addr" || low[5] != "arpa" {
            continue;
        }
        let Ok(o) = low[..4].iter().map(|s| s.parse::<u8>()).collect::<Result<Vec<u8>, _>>() else { continue };
        let ip = Ipv4Addr::new(o[3], o[2], o[1], o[0]);
        if let Some((labels, _)) = wire::read_name(p, r.data_at)
            && !labels.is_empty()
        {
            out.push((ip, wire::join(&labels)));
        }
    }
    out
}

/// Fragt alle Adressen ab und sammelt Antworten bis `deadline`.
pub fn resolve(ips: &[Ipv4Addr], own_ip: Ipv4Addr, deadline: Instant) -> HashMap<Ipv4Addr, String> {
    let mut found = HashMap::new();
    let Ok(sock) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else { return found };
    let _ = sock.set_multicast_ttl_v4(255);
    set_multicast_if(&sock, own_ip);
    for chunk in ips.chunks(PER_PACKET) {
        let _ = sock.send_to(&query(chunk), MDNS);
    }
    for ip in ips {
        let _ = sock.send_to(&query(&[*ip]), SocketAddrV4::new(*ip, 5353));
    }
    let wanted: HashSet<Ipv4Addr> = ips.iter().copied().collect();
    let mut buf = [0u8; 9000];
    while found.len() < wanted.len() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || sock.set_read_timeout(Some(left)).is_err() {
            break;
        }
        let Ok((n, from)) = sock.recv_from(&mut buf) else { break };
        let SocketAddr::V4(from) = from else { continue };
        found.extend(own_names(*from.ip(), &buf[..n], &wanted));
    }
    found
}

/// Namen aus einer Antwort von `from` – nur für Adressen, nach denen wir gefragt haben, und nur
/// über den Absender selbst. Kein Gerät soll anderen Geräten Namen geben können (sonst könnte
/// jeder im Netz z. B. den Router „bank-login“ nennen).
pub fn own_names(from: Ipv4Addr, packet: &[u8], wanted: &HashSet<Ipv4Addr>) -> Vec<(Ipv4Addr, String)> {
    parse(packet).into_iter().filter(|(ip, _)| *ip == from && wanted.contains(ip)).collect()
}

fn set_multicast_if(sock: &UdpSocket, ip: Ipv4Addr) {
    let addr = libc::in_addr { s_addr: u32::from(ip).to_be() };
    // SAFETY: gültiger Socket, Zeiger auf eine lokale in_addr mit passender Länge.
    unsafe {
        libc::setsockopt(
            sock.as_raw_fd(),
            libc::IPPROTO_IP,
            libc::IP_MULTICAST_IF,
            (&raw const addr).cast(),
            size_of::<libc::in_addr>() as libc::socklen_t,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Baut eine Antwort, wie Avahi sie schickt: Frage wiederholt, PTR mit komprimiertem Namen.
    fn answer(ip: Ipv4Addr, name: &[&[u8]]) -> Vec<u8> {
        let mut p = query(&[ip]);
        p[2] = 0x84; // Antwort, autoritativ
        p[7] = 1; // eine Antwort
        p.extend_from_slice(&[0xC0, 12]); // Name = die Frage
        p.extend_from_slice(&TYPE_PTR.to_be_bytes());
        p.extend_from_slice(&[0, 1, 0, 0, 0, 10]); // Klasse IN, TTL
        let mut data = Vec::new();
        wire::put_name(&mut data, name);
        p.extend_from_slice(&(data.len() as u16).to_be_bytes());
        p.extend_from_slice(&data);
        p
    }

    #[test]
    fn query_layout() {
        let q = query(&[Ipv4Addr::new(192, 168, 1, 20)]);
        assert_eq!(&q[4..6], &[0, 1]);
        assert_eq!(&q[12..16], b"\x0220\x01");
        assert!(q.ends_with(&[0, 12, 0x80, 1]));
    }

    #[test]
    fn parses_ptr_answers() {
        let ip = Ipv4Addr::new(192, 168, 1, 20);
        let p = answer(ip, &[b"drucker", b"local"]);
        assert_eq!(parse(&p), vec![(ip, "drucker.local".to_string())]);
        // Fragen (ohne QR-Bit) werden ignoriert
        assert!(parse(&query(&[ip])).is_empty());
        // abgeschnittene Antwort: kein Absturz, kein Ergebnis
        assert!(parse(&p[..p.len() - 3]).is_empty());
    }

    #[test]
    fn only_the_device_itself_may_name_itself() {
        let router = Ipv4Addr::new(192, 168, 1, 1);
        let attacker = Ipv4Addr::new(192, 168, 1, 66);
        let wanted: HashSet<Ipv4Addr> = [router].into();
        let fake = answer(router, &[b"bank-login", b"local"]);
        assert!(own_names(attacker, &fake, &wanted).is_empty(), "fremdes Gerät benennt den Router");
        assert_eq!(own_names(router, &fake, &wanted), vec![(router, "bank-login.local".to_string())]);
        assert!(own_names(attacker, &answer(attacker, &[b"x"]), &wanted).is_empty(), "nicht gefragt");
    }
}
