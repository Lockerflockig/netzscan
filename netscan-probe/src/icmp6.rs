//! IPv6-Geräte finden: ICMPv6-Echo an alle Knoten (`ff02::1`) und die Antworten mitlesen.
//!
//! - **Senden** über einen ICMPv6-Raw-Socket je eigener Adresse (link-lokal, ULA, global).
//!   So antworten Geräte auch mit ihren globalen Adressen, nicht nur mit `fe80::…`.
//!   Die Prüfsumme setzt bei ICMPv6-Raw-Sockets der Kernel.
//! - **Empfangen** über einen `AF_PACKET`-Socket: der liefert zu jedem Paket die
//!   Absender-MAC mit – ohne Umweg über die Nachbartabelle. Gemeldet werden nur Geräte, die
//!   **jetzt** geantwortet haben (keine „Geister“ aus veralteten Einträgen).
//!
//! Beide Sockets brauchen `cap_net_raw` und werden geöffnet, bevor der Probe seine Rechte abgibt.
//! Fehlt IPv6 (Kernel ohne IPv6, keine Adresse), wird der Teil still übersprungen.

use std::collections::HashSet;
use std::io;
use std::mem;
use std::net::Ipv6Addr;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

const ETH_P_IPV6: u16 = 0x86DD;
const ECHO_REQUEST: u8 = 128;
const ECHO_REPLY: u8 = 129;
const NEXT_HEADER_ICMPV6: u8 = 58;
/// So viele eigene Absenderadressen werden höchstens benutzt.
const MAX_SOURCES: usize = 8;
const ALL_NODES: Ipv6Addr = Ipv6Addr::new(0xff02, 0, 0, 0, 0, 0, 0, 1);
/// Zweite Runde für Geräte, die beim ersten Mal schlafen.
const RESEND_AFTER: Duration = Duration::from_millis(900);

pub struct Icmp6 {
    senders: Vec<OwnedFd>,
    recv: OwnedFd,
    ifindex: i32,
    own_mac: [u8; 6],
    own: Vec<Ipv6Addr>,
    id: u16,
}

fn check(rc: libc::c_int) -> io::Result<libc::c_int> {
    if rc < 0 { Err(io::Error::last_os_error()) } else { Ok(rc) }
}

fn setopt<T>(fd: &OwnedFd, level: libc::c_int, name: libc::c_int, val: &T) -> io::Result<()> {
    // SAFETY: val zeigt auf einen gültigen Wert der angegebenen Größe.
    check(unsafe {
        libc::setsockopt(fd.as_raw_fd(), level, name, (val as *const T).cast(), mem::size_of::<T>() as libc::socklen_t)
    })
    .map(|_| ())
}

impl Icmp6 {
    /// Öffnet die Sockets. `addrs` = eigene IPv6-Adressen der Schnittstelle mit Scope-ID.
    pub fn open(ifindex: i32, own_mac: [u8; 6], addrs: &[(Ipv6Addr, u32)]) -> io::Result<Icmp6> {
        // SAFETY: einfacher Systemaufruf, Ergebnis wird geprüft und sofort in OwnedFd übernommen.
        let recv = unsafe {
            OwnedFd::from_raw_fd(check(libc::socket(
                libc::AF_PACKET,
                libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
                i32::from(ETH_P_IPV6.to_be()),
            ))?)
        };
        // SAFETY: sockaddr_ll ist ein reines C-Struct; Nullen sind gültig.
        let mut ll: libc::sockaddr_ll = unsafe { mem::zeroed() };
        ll.sll_family = libc::AF_PACKET as u16;
        ll.sll_protocol = ETH_P_IPV6.to_be();
        ll.sll_ifindex = ifindex;
        // SAFETY: ll ist vollständig initialisiert, Länge passt.
        check(unsafe {
            libc::bind(recv.as_raw_fd(), (&raw const ll).cast(), mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t)
        })?;

        let mut senders = Vec::new();
        let mut own = Vec::new();
        for (addr, scope) in addrs.iter().take(MAX_SOURCES) {
            if addr.is_loopback() || addr.is_multicast() {
                continue;
            }
            // Fehler hier (z. B. Kernel ohne IPv6) beenden den IPv6-Teil.
            // SAFETY: wie oben.
            let fd = unsafe {
                OwnedFd::from_raw_fd(check(libc::socket(
                    libc::AF_INET6,
                    libc::SOCK_RAW | libc::SOCK_CLOEXEC,
                    libc::IPPROTO_ICMPV6,
                ))?)
            };
            setopt(&fd, libc::IPPROTO_IPV6, libc::IPV6_MULTICAST_IF, &ifindex)?;
            setopt(&fd, libc::IPPROTO_IPV6, libc::IPV6_MULTICAST_HOPS, &1i32)?;
            setopt(&fd, libc::IPPROTO_IPV6, libc::IPV6_MULTICAST_LOOP, &0i32)?;
            let sa = sockaddr6(*addr, *scope);
            // SAFETY: sa ist vollständig initialisiert, Länge passt.
            let bound = check(unsafe {
                libc::bind(
                    fd.as_raw_fd(),
                    (&raw const sa).cast(),
                    mem::size_of::<libc::sockaddr_in6>() as libc::socklen_t,
                )
            });
            if bound.is_ok() {
                senders.push(fd);
                own.push(*addr);
            }
        }
        if senders.is_empty() {
            return Err(io::Error::new(io::ErrorKind::AddrNotAvailable, "no usable IPv6 address"));
        }
        let id = (std::process::id() & 0xFFFF) as u16;
        Ok(Icmp6 { senders, recv, ifindex, own_mac, own, id })
    }

    fn send_all(&self, seq: u16) {
        let pkt = echo_request(self.id, seq);
        let dest = sockaddr6(ALL_NODES, self.ifindex as u32);
        for fd in &self.senders {
            // SAFETY: pkt und dest leben bis zum Ende des Aufrufs; Fehler (z. B. Adresse noch
            // „tentative“) sind egal, die anderen Absender laufen weiter.
            unsafe {
                libc::sendto(
                    fd.as_raw_fd(),
                    pkt.as_ptr().cast(),
                    pkt.len(),
                    0,
                    (&raw const dest).cast(),
                    mem::size_of::<libc::sockaddr_in6>() as libc::socklen_t,
                );
            }
        }
    }

    /// Schickt die Echos und meldet jede neue Antwort (Adresse, MAC) bis `deadline`.
    pub fn scan(&self, deadline: Instant, mut found: impl FnMut(Ipv6Addr, [u8; 6])) -> io::Result<()> {
        let started = Instant::now();
        self.send_all(1);
        let mut resent = false;
        let mut seen: HashSet<(Ipv6Addr, [u8; 6])> = HashSet::new();
        let mut buf = [0u8; 1500];
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Ok(());
            }
            if !resent && now >= started + RESEND_AFTER {
                self.send_all(2);
                resent = true;
            }
            let mut wait = deadline - now;
            if !resent {
                wait = wait.min((started + RESEND_AFTER).saturating_duration_since(now));
            }
            let mut pfd = libc::pollfd { fd: self.recv.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: pfd ist gültig, Anzahl 1.
            let rc = unsafe { libc::poll(&mut pfd, 1, wait.as_millis().clamp(1, i32::MAX as u128) as i32) };
            if rc < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e);
            }
            if rc == 0 {
                continue;
            }
            // SAFETY: sockaddr_ll ist ein reines C-Struct; recvfrom füllt höchstens `len` Bytes.
            let mut from: libc::sockaddr_ll = unsafe { mem::zeroed() };
            let mut len = mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t;
            // SAFETY: buf und from sind beschreibbar und so groß wie angegeben.
            let n = unsafe {
                libc::recvfrom(
                    self.recv.as_raw_fd(),
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                    libc::MSG_DONTWAIT,
                    (&raw mut from).cast(),
                    &mut len,
                )
            };
            if n < 0 {
                continue;
            }
            // Eigene ausgehende Pakete sieht ein AF_PACKET-Socket auch – überspringen.
            if from.sll_pkttype == libc::PACKET_OUTGOING || from.sll_halen != 6 {
                continue;
            }
            let mut mac = [0u8; 6];
            mac.copy_from_slice(&from.sll_addr[..6]);
            if mac == self.own_mac {
                continue;
            }
            if let Some(src) = parse_reply(&buf[..n as usize], self.id, &self.own)
                && seen.insert((src, mac))
            {
                found(src, mac);
            }
        }
    }
}

fn sockaddr6(addr: Ipv6Addr, scope: u32) -> libc::sockaddr_in6 {
    // SAFETY: sockaddr_in6 ist ein reines C-Struct; Nullen sind gültig.
    let mut sa: libc::sockaddr_in6 = unsafe { mem::zeroed() };
    sa.sin6_family = libc::AF_INET6 as libc::sa_family_t;
    sa.sin6_addr.s6_addr = addr.octets();
    // Die Scope-ID ist nur bei link-lokalen und Multicast-Adressen sinnvoll.
    if addr.segments()[0] & 0xffc0 == 0xfe80 || addr.is_multicast() {
        sa.sin6_scope_id = scope;
    }
    sa
}

/// ICMPv6-Echo-Anfrage (Prüfsumme 0, setzt der Kernel).
pub fn echo_request(id: u16, seq: u16) -> Vec<u8> {
    let mut p = vec![ECHO_REQUEST, 0, 0, 0];
    p.extend_from_slice(&id.to_be_bytes());
    p.extend_from_slice(&seq.to_be_bytes());
    p.extend_from_slice(b"netscan");
    p
}

/// Prüft ein IPv6-Paket: Echo-Antwort mit unserer Kennung an eine unserer Adressen?
/// Gibt die Absenderadresse zurück.
pub fn parse_reply(p: &[u8], id: u16, own: &[Ipv6Addr]) -> Option<Ipv6Addr> {
    if p.len() < 48 || p[0] >> 4 != 6 || p[6] != NEXT_HEADER_ICMPV6 {
        return None;
    }
    let src = Ipv6Addr::from(<[u8; 16]>::try_from(&p[8..24]).ok()?);
    let dst = Ipv6Addr::from(<[u8; 16]>::try_from(&p[24..40]).ok()?);
    let icmp = &p[40..];
    if icmp[0] != ECHO_REPLY || u16::from_be_bytes([icmp[4], icmp[5]]) != id || !own.contains(&dst) {
        return None;
    }
    if src.is_unspecified() || src.is_multicast() || src.is_loopback() {
        return None;
    }
    Some(src)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(src: Ipv6Addr, dst: Ipv6Addr, kind: u8, id: u16) -> Vec<u8> {
        let mut p = vec![0x60, 0, 0, 0, 0, 16, NEXT_HEADER_ICMPV6, 64];
        p.extend_from_slice(&src.octets());
        p.extend_from_slice(&dst.octets());
        p.extend_from_slice(&[kind, 0, 0xab, 0xcd]);
        p.extend_from_slice(&id.to_be_bytes());
        p.extend_from_slice(&[0, 1]);
        p.extend_from_slice(b"netscan");
        p
    }

    #[test]
    fn echo_request_layout() {
        let p = echo_request(0x1234, 2);
        assert_eq!(&p[..8], &[128, 0, 0, 0, 0x12, 0x34, 0, 2]);
    }

    #[test]
    fn reply_filtering() {
        let me: Ipv6Addr = "fe80::1".parse().unwrap();
        let other: Ipv6Addr = "fe80::abcd".parse().unwrap();
        let own = [me];
        assert_eq!(parse_reply(&reply(other, me, ECHO_REPLY, 7), 7, &own), Some(other));
        assert_eq!(parse_reply(&reply(other, me, ECHO_REPLY, 8), 7, &own), None, "fremde Kennung");
        assert_eq!(parse_reply(&reply(other, me, ECHO_REQUEST, 7), 7, &own), None, "keine Antwort");
        assert_eq!(parse_reply(&reply(other, other, ECHO_REPLY, 7), 7, &own), None, "nicht an uns");
        assert_eq!(parse_reply(&reply(ALL_NODES, me, ECHO_REPLY, 7), 7, &own), None, "Multicast-Absender");
        let short = reply(other, me, ECHO_REPLY, 7);
        assert_eq!(parse_reply(&short[..40], 7, &own), None);
        let mut v4 = reply(other, me, ECHO_REPLY, 7);
        v4[0] = 0x45;
        assert_eq!(parse_reply(&v4, 7, &own), None);
    }
}
