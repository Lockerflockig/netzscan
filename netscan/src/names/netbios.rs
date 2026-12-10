//! Namen per NetBIOS (Windows, Samba, viele NAS und Drucker): „Node Status“-Anfrage an UDP 137.
//!
//! Das Gerät antwortet mit der Liste seiner NetBIOS-Namen; wir nehmen den Rechnernamen
//! (Endung 0x00 bzw. 0x20, kein Gruppenname).

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::Instant;

use super::wire;

const TYPE_NBSTAT: u16 = 0x21;

/// `*` mit 15 Null-Bytes, „first level encoded“: jedes Byte wird zu zwei Buchstaben `A`–`P`.
fn wildcard_name() -> [u8; 32] {
    let mut raw = [0u8; 16];
    raw[0] = b'*';
    let mut out = [0u8; 32];
    for (i, b) in raw.iter().enumerate() {
        out[2 * i] = b'A' + (b >> 4);
        out[2 * i + 1] = b'A' + (b & 0x0F);
    }
    out
}

pub fn query(id: u16) -> Vec<u8> {
    let mut p = wire::header(id, 0, 1);
    wire::put_name(&mut p, &[&wildcard_name()]);
    p.extend_from_slice(&TYPE_NBSTAT.to_be_bytes());
    p.extend_from_slice(&1u16.to_be_bytes()); // Klasse IN
    p
}

/// Rechnername aus einer Node-Status-Antwort.
pub fn parse(p: &[u8]) -> Option<String> {
    if wire::u16_at(p, 2)? & 0x8000 == 0 {
        return None;
    }
    let rec = wire::records(p)?.into_iter().find(|r| r.rtype == TYPE_NBSTAT)?;
    let count = *rec.data.first()? as usize;
    let mut fallback = None;
    for i in 0..count {
        let e = rec.data.get(1 + i * 18..1 + (i + 1) * 18)?;
        let (name, suffix, flags) = (&e[..15], e[15], u16::from_be_bytes([e[16], e[17]]));
        if flags & 0x8000 != 0 {
            continue; // Gruppenname (Arbeitsgruppe)
        }
        let text: String = name.iter().map(|&b| b as char).collect::<String>().trim_end().to_string();
        if text.is_empty() || text.starts_with('\u{1}') {
            continue;
        }
        match suffix {
            0x00 => return Some(text),
            0x20 => fallback = fallback.or(Some(text)),
            _ => {}
        }
    }
    fallback
}

pub fn resolve(ips: &[Ipv4Addr], deadline: Instant) -> HashMap<Ipv4Addr, String> {
    let mut found = HashMap::new();
    let Ok(sock) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else { return found };
    let id = (std::process::id() & 0xFFFF) as u16;
    let q = query(id);
    for ip in ips {
        let _ = sock.send_to(&q, (*ip, 137));
    }
    let mut buf = [0u8; 2048];
    while found.len() < ips.len() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || sock.set_read_timeout(Some(left)).is_err() {
            break;
        }
        let (n, from) = match sock.recv_from(&mut buf) {
            Ok(r) => r,
            Err(e) if super::keep_listening(&e) => continue,
            Err(_) => break,
        };
        let SocketAddr::V4(from) = from else { continue };
        let ip = *from.ip();
        if wire::u16_at(&buf[..n], 0) != Some(id) || !ips.contains(&ip) {
            continue;
        }
        if let Some(name) = parse(&buf[..n]) {
            found.insert(ip, name);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, suffix: u8, group: bool) -> Vec<u8> {
        let mut e = format!("{name:<15}").into_bytes();
        e.push(suffix);
        e.extend_from_slice(if group { &[0x84, 0] } else { &[0x04, 0] });
        e
    }

    fn answer(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut p = query(0x1234);
        p[2] = 0x84;
        p[5] = 0; // keine Frage in der Antwort
        p[7] = 1;
        p.truncate(12);
        wire::put_name(&mut p, &[&wildcard_name()]);
        p.extend_from_slice(&TYPE_NBSTAT.to_be_bytes());
        p.extend_from_slice(&[0, 1, 0, 0, 0, 0]);
        let mut data = vec![entries.len() as u8];
        for e in entries {
            data.extend_from_slice(e);
        }
        data.extend_from_slice(&[0; 6]); // MAC (Statistik), wird nicht gebraucht
        p.extend_from_slice(&(data.len() as u16).to_be_bytes());
        p.extend_from_slice(&data);
        p
    }

    #[test]
    fn query_layout() {
        let q = query(0x1234);
        assert_eq!(&q[..2], &[0x12, 0x34]);
        assert_eq!(q[12], 32);
        assert_eq!(&q[13..15], b"CK");
        assert!(q.ends_with(&[0, 0, 0x21, 0, 1]));
    }

    #[test]
    fn picks_workstation_name() {
        let p = answer(&[
            entry("WORKGROUP", 0x00, true),
            entry("NAS-KELLER", 0x20, false),
            entry("NAS-KELLER", 0x00, false),
        ]);
        assert_eq!(parse(&p).as_deref(), Some("NAS-KELLER"));
        let only_server = answer(&[entry("DRUCKER", 0x20, false)]);
        assert_eq!(parse(&only_server).as_deref(), Some("DRUCKER"));
        let only_group = answer(&[entry("WORKGROUP", 0x00, true)]);
        assert_eq!(parse(&only_group), None);
        assert_eq!(parse(&p[..p.len() - 30]), None);
    }
}
