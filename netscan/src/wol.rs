//! Wake-on-LAN: das „Magic Packet“ (6 × 0xFF, dann 16 × die MAC) per UDP-Broadcast.
//! Braucht keine Sonderrechte.

use std::net::{Ipv4Addr, UdpSocket};

use anyhow::{Context, Result};
use common::netinfo;

pub fn magic_packet(mac: [u8; 6]) -> [u8; 102] {
    let mut p = [0xFFu8; 102];
    for i in 0..16 {
        p[6 + i * 6..12 + i * 6].copy_from_slice(&mac);
    }
    p
}

/// Schickt das Paket an 255.255.255.255 und an die Broadcast-Adresse des eigenen Netzes (Port 9).
/// Gibt die Ziele zurück.
pub fn send(mac: &str) -> Result<Vec<String>> {
    let bytes = netinfo::mac_bytes(mac).context("invalid MAC address")?;
    let pkt = magic_packet(bytes);
    let sock = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).context("cannot open UDP socket")?;
    sock.set_broadcast(true)?;
    let mut targets = vec![Ipv4Addr::BROADCAST];
    if let Ok(cur) = netinfo::detect() {
        let mask = if cur.prefix == 0 { 0 } else { u32::MAX << (32 - u32::from(cur.prefix.min(32))) };
        let bcast = Ipv4Addr::from(u32::from(cur.ip) | !mask);
        if bcast != Ipv4Addr::BROADCAST {
            targets.push(bcast);
        }
    }
    let mut sent = Vec::new();
    for t in targets {
        if sock.send_to(&pkt, (t, 9)).is_ok() {
            sent.push(format!("{t}:9"));
        }
    }
    if sent.is_empty() {
        anyhow::bail!("could not send the magic packet (no network?)");
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_layout() {
        let mac = [0xb8, 0x27, 0xeb, 0x12, 0x34, 0x56];
        let p = magic_packet(mac);
        assert_eq!(&p[..6], &[0xFF; 6]);
        assert_eq!(&p[6..12], &mac);
        assert_eq!(&p[96..102], &mac);
    }
}
