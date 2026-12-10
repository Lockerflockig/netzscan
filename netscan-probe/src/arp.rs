//! ARP-Scan über einen `AF_PACKET`-Socket (braucht `cap_net_raw`).
//!
//! Mit `SOCK_DGRAM` baut der Kernel den Ethernet-Rahmen selbst; wir schicken und
//! empfangen nur den 28 Byte langen ARP-Teil.

use std::collections::{HashMap, HashSet};
use std::io;
use std::mem;
use std::net::Ipv4Addr;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

const ETH_P_ARP: u16 = 0x0806;
const ARP_REQUEST: u16 = 1;
const ARP_REPLY: u16 = 2;

/// Wie oft unbeantwortete Adressen erneut gefragt werden (1 = einmal fragen).
const ROUNDS: usize = 3;
/// Wartezeit nach der ersten Runde bzw. nach den Wiederholungen.
const WAIT_FIRST: Duration = Duration::from_millis(1000);
const WAIT_RETRY: Duration = Duration::from_millis(600);
/// Pause zwischen zwei Anfragen (begrenzt die Last bei /22: ~1 s pro Runde).
const PACING: Duration = Duration::from_millis(1);

pub struct ArpSocket {
    fd: OwnedFd,
    ifindex: i32,
    own_mac: [u8; 6],
    own_ip: Ipv4Addr,
}

impl ArpSocket {
    pub fn open(ifindex: i32, own_mac: [u8; 6], own_ip: Ipv4Addr) -> io::Result<ArpSocket> {
        // SAFETY: einfache Systemaufrufe; der Rückgabewert wird geprüft, der fd sofort in OwnedFd übernommen.
        let fd = unsafe {
            libc::socket(libc::AF_PACKET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, i32::from(ETH_P_ARP.to_be()))
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: fd ist gültig und gehört ab hier OwnedFd.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let sock = ArpSocket { fd, ifindex, own_mac, own_ip };
        let addr = sock.link_addr([0; 6]);
        // SAFETY: addr ist ein vollständig initialisiertes sockaddr_ll mit passender Länge.
        let rc = unsafe {
            libc::bind(
                sock.fd.as_raw_fd(),
                (&raw const addr).cast::<libc::sockaddr>(),
                mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t,
            )
        };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(sock)
    }

    fn link_addr(&self, dest: [u8; 6]) -> libc::sockaddr_ll {
        // SAFETY: sockaddr_ll ist ein reines C-Struct, Nullen sind ein gültiger Anfangswert.
        let mut a: libc::sockaddr_ll = unsafe { mem::zeroed() };
        a.sll_family = libc::AF_PACKET as u16;
        a.sll_protocol = ETH_P_ARP.to_be();
        a.sll_ifindex = self.ifindex;
        a.sll_halen = 6;
        a.sll_addr[..6].copy_from_slice(&dest);
        a
    }

    fn send_request(&self, target: Ipv4Addr) -> io::Result<()> {
        let pkt = build_request(self.own_mac, self.own_ip, target);
        let dest = self.link_addr([0xff; 6]);
        // SAFETY: pkt und dest leben bis zum Ende des Aufrufs, Längen stimmen.
        let rc = unsafe {
            libc::sendto(
                self.fd.as_raw_fd(),
                pkt.as_ptr().cast(),
                pkt.len(),
                0,
                (&raw const dest).cast::<libc::sockaddr>(),
                mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t,
            )
        };
        if rc < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    /// Wartet höchstens `timeout` auf eine ARP-Antwort an uns.
    fn recv_reply(&self, timeout: Duration) -> io::Result<Option<(Ipv4Addr, [u8; 6])>> {
        let mut pfd = libc::pollfd { fd: self.fd.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let ms = timeout.as_millis().min(i32::MAX as u128) as i32;
        // SAFETY: pfd ist gültig, Anzahl 1.
        let rc = unsafe { libc::poll(&mut pfd, 1, ms) };
        if rc < 0 {
            let e = io::Error::last_os_error();
            return if e.kind() == io::ErrorKind::Interrupted { Ok(None) } else { Err(e) };
        }
        if rc == 0 {
            return Ok(None);
        }
        let mut buf = [0u8; 128];
        // SAFETY: buf ist beschreibbar und so groß wie angegeben.
        let n = unsafe { libc::recv(self.fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), libc::MSG_DONTWAIT) };
        if n < 0 {
            let e = io::Error::last_os_error();
            return if e.kind() == io::ErrorKind::WouldBlock { Ok(None) } else { Err(e) };
        }
        Ok(parse_reply(&buf[..n as usize], self.own_ip))
    }
}

/// Baut eine ARP-Anfrage „Wer hat `target`? Antworte an `own_ip`/`own_mac`“.
pub fn build_request(own_mac: [u8; 6], own_ip: Ipv4Addr, target: Ipv4Addr) -> [u8; 28] {
    let mut p = [0u8; 28];
    p[0..2].copy_from_slice(&1u16.to_be_bytes()); // Hardware: Ethernet
    p[2..4].copy_from_slice(&0x0800u16.to_be_bytes()); // Protokoll: IPv4
    p[4] = 6;
    p[5] = 4;
    p[6..8].copy_from_slice(&ARP_REQUEST.to_be_bytes());
    p[8..14].copy_from_slice(&own_mac);
    p[14..18].copy_from_slice(&own_ip.octets());
    // p[18..24]: Ziel-MAC unbekannt = 0
    p[24..28].copy_from_slice(&target.octets());
    p
}

/// Liest eine ARP-Antwort, die an `own_ip` gerichtet ist. Alles andere → `None`.
pub fn parse_reply(p: &[u8], own_ip: Ipv4Addr) -> Option<(Ipv4Addr, [u8; 6])> {
    if p.len() < 28 || p[0..2] != [0, 1] || p[2..4] != [8, 0] || p[4] != 6 || p[5] != 4 {
        return None;
    }
    if u16::from_be_bytes([p[6], p[7]]) != ARP_REPLY {
        return None;
    }
    let sender_mac: [u8; 6] = p[8..14].try_into().ok()?;
    let sender_ip = Ipv4Addr::new(p[14], p[15], p[16], p[17]);
    let target_ip = Ipv4Addr::new(p[24], p[25], p[26], p[27]);
    (target_ip == own_ip && sender_mac != [0; 6]).then_some((sender_ip, sender_mac))
}

/// Welche Antworten schon gemeldet wurden. Gemeldet wird jede **neue (IP, MAC)-Kombination**:
/// antwortet eine zweite MAC auf dieselbe IP, ist das ein IP-Konflikt, den netscan anzeigt.
pub struct Replies {
    wanted: HashSet<Ipv4Addr>,
    answered: HashSet<Ipv4Addr>,
    pairs: HashSet<(Ipv4Addr, [u8; 6])>,
}

impl Replies {
    pub fn new(targets: &[Ipv4Addr]) -> Replies {
        Replies { wanted: targets.iter().copied().collect(), answered: HashSet::new(), pairs: HashSet::new() }
    }

    /// `true`, wenn diese Antwort gemeldet werden soll.
    pub fn accept(&mut self, ip: Ipv4Addr, mac: [u8; 6]) -> bool {
        if !self.wanted.contains(&ip) || !self.pairs.insert((ip, mac)) {
            return false;
        }
        self.answered.insert(ip);
        true
    }

    pub fn answered(&self, ip: &Ipv4Addr) -> bool {
        self.answered.contains(ip)
    }

    pub fn all_answered(&self) -> bool {
        self.answered.len() == self.wanted.len()
    }
}

/// Fragt alle `targets` ab und ruft `found` für jede neue (IP, MAC)-Antwort sofort auf.
pub fn scan(sock: &ArpSocket, targets: &[Ipv4Addr], mut found: impl FnMut(Ipv4Addr, [u8; 6], f32)) -> io::Result<()> {
    let mut sent_at: HashMap<Ipv4Addr, Instant> = HashMap::new();
    let mut seen = Replies::new(targets);

    let mut handle = |reply: Option<(Ipv4Addr, [u8; 6])>, sent_at: &HashMap<Ipv4Addr, Instant>, seen: &mut Replies| {
        if let Some((ip, mac)) = reply
            && seen.accept(ip, mac)
        {
            let rtt = sent_at.get(&ip).map(|t| t.elapsed().as_secs_f32() * 1000.0).unwrap_or(0.0);
            found(ip, mac, rtt);
        }
    };

    for round in 0..ROUNDS {
        let pending: Vec<Ipv4Addr> = targets.iter().copied().filter(|ip| !seen.answered(ip)).collect();
        if pending.is_empty() {
            break;
        }
        for ip in pending {
            match sock.send_request(ip) {
                Ok(()) => {}
                // Sendepuffer voll: kurz warten und weitermachen, die nächste Runde fragt erneut.
                Err(e) if e.raw_os_error() == Some(libc::ENOBUFS) || e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
            sent_at.insert(ip, Instant::now());
            // Die Pause nutzen wir gleich zum Einsammeln von Antworten.
            let reply = sock.recv_reply(PACING)?;
            handle(reply, &sent_at, &mut seen);
        }
        let deadline = Instant::now() + if round == 0 { WAIT_FIRST } else { WAIT_RETRY };
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            if seen.all_answered() {
                break;
            }
            let reply = sock.recv_reply(left)?;
            handle(reply, &sent_at, &mut seen);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_layout() {
        let p = build_request([1, 2, 3, 4, 5, 6], Ipv4Addr::new(10, 0, 0, 2), Ipv4Addr::new(10, 0, 0, 9));
        assert_eq!(&p[0..8], &[0, 1, 8, 0, 6, 4, 0, 1]);
        assert_eq!(&p[8..14], &[1, 2, 3, 4, 5, 6]);
        assert_eq!(&p[14..18], &[10, 0, 0, 2]);
        assert_eq!(&p[18..24], &[0; 6]);
        assert_eq!(&p[24..28], &[10, 0, 0, 9]);
    }

    fn reply(sender_ip: [u8; 4], target_ip: [u8; 4], op: u8) -> Vec<u8> {
        let mut p = vec![0, 1, 8, 0, 6, 4, 0, op];
        p.extend([0xb8, 0x27, 0xeb, 1, 2, 3]);
        p.extend(sender_ip);
        p.extend([1, 2, 3, 4, 5, 6]);
        p.extend(target_ip);
        p
    }

    #[test]
    fn second_mac_for_same_ip_is_reported() {
        let ip = Ipv4Addr::new(10, 0, 0, 9);
        let (a, b) = ([1, 1, 1, 1, 1, 1], [2, 2, 2, 2, 2, 2]);
        let mut r = Replies::new(&[ip]);
        assert!(r.accept(ip, a), "erste Antwort");
        assert!(!r.accept(ip, a), "Wiederholung derselben MAC");
        assert!(r.accept(ip, b), "zweite MAC = Konflikt");
        assert!(!r.accept(Ipv4Addr::new(10, 0, 0, 10), a), "nicht gefragt");
        assert!(r.all_answered());
    }

    #[test]
    fn reply_parsing() {
        let me = Ipv4Addr::new(10, 0, 0, 2);
        let ok = parse_reply(&reply([10, 0, 0, 9], [10, 0, 0, 2], 2), me);
        assert_eq!(ok, Some((Ipv4Addr::new(10, 0, 0, 9), [0xb8, 0x27, 0xeb, 1, 2, 3])));
        assert_eq!(parse_reply(&reply([10, 0, 0, 9], [10, 0, 0, 2], 1), me), None, "Anfrage, keine Antwort");
        assert_eq!(parse_reply(&reply([10, 0, 0, 9], [10, 0, 0, 3], 2), me), None, "nicht an uns");
        assert_eq!(parse_reply(&[0, 1, 8], me), None, "zu kurz");
    }
}
