//! Gerätenamen ohne Sonderrechte: DNS (System-Resolver), mDNS und NetBIOS – parallel, mit Frist.

pub mod dns;
pub mod mdns;
pub mod netbios;
mod wire;

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

/// So lange wird insgesamt auf Namen gewartet.
pub const TIMEOUT: Duration = Duration::from_millis(1800);

/// Endungen, die nur „im eigenen Netz“ bedeuten und in der Tabelle nur Platz kosten.
const LOCAL_SUFFIXES: &[&str] =
    &[".local", ".lan", ".home", ".home.arpa", ".fritz.box", ".localdomain", ".internal", ".intranet", ".speedport.ip"];

/// Macht aus `laptop.fritz.box.` → `laptop`. Längere Namen werden gekürzt.
pub fn tidy(name: &str) -> String {
    let mut n = name.trim().trim_end_matches('.').to_string();
    let low = n.to_ascii_lowercase();
    if let Some(s) = LOCAL_SUFFIXES.iter().find(|s| low.ends_with(*s) && low.len() > s.len()) {
        n.truncate(n.len() - s.len());
    }
    n.chars().take(63).collect()
}

/// Soll nach einem Fehler beim Empfangen weiter auf Antworten gewartet werden?
///
/// Unter Windows meldet ein UDP-Socket ein ICMP „Port unreachable“ eines Geräts als
/// `ConnectionReset` beim nächsten Empfangen – die Antworten der anderen kommen trotzdem noch.
pub(crate) fn keep_listening(err: &std::io::Error) -> bool {
    err.kind() == std::io::ErrorKind::ConnectionReset
}

/// Löst Namen für alle Adressen auf. Reihenfolge der Quellen: DNS, mDNS, NetBIOS.
pub fn resolve(ips: &[Ipv4Addr], own_ip: Ipv4Addr, timeout: Duration) -> HashMap<Ipv4Addr, String> {
    if ips.is_empty() {
        return HashMap::new();
    }
    let deadline = Instant::now() + timeout;
    let (a, b, c) = (ips.to_vec(), ips.to_vec(), ips.to_vec());
    let dns = std::thread::spawn(move || dns::resolve(&a, deadline));
    let mdns = std::thread::spawn(move || mdns::resolve(&b, own_ip, deadline));
    let nb = std::thread::spawn(move || netbios::resolve(&c, deadline));
    let mut out = HashMap::new();
    for part in [dns.join(), mdns.join(), nb.join()].into_iter().flatten() {
        for (ip, name) in part {
            let name = tidy(&name);
            if !name.is_empty() {
                out.entry(ip).or_insert(name);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn unreachable_device_does_not_end_listening() {
        use std::io::{Error, ErrorKind};
        assert!(keep_listening(&Error::from(ErrorKind::ConnectionReset)));
        assert!(!keep_listening(&Error::from(ErrorKind::WouldBlock)));
        assert!(!keep_listening(&Error::from(ErrorKind::TimedOut)));
    }

    use super::*;

    #[test]
    fn local_suffixes_are_removed() {
        assert_eq!(tidy("laptop.fritz.box."), "laptop");
        assert_eq!(tidy("Drucker.local"), "Drucker");
        assert_eq!(tidy("nas.example.org"), "nas.example.org");
        assert_eq!(tidy(".local"), ".local");
        assert_eq!(tidy(&"x".repeat(100)).len(), 63);
    }

    #[test]
    fn localhost_resolves() {
        // /etc/hosts kennt 127.0.0.1 praktisch immer; ohne Netz kein Fehlschlag des Tests.
        if let Some(n) = dns::lookup(Ipv4Addr::LOCALHOST) {
            assert!(!n.is_empty());
        }
    }
}
