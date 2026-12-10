//! IP-Konflikte: mehrere Geräte (MACs) antworten auf dieselbe IPv4-Adresse.
//!
//! Bei festen IPs ist das der typische Fehler einer falschen Absprache. Unter Linux meldet der
//! Probe jede weitere MAC für eine IP; zusätzlich erkennt [`jumped`] eine IP, die zwischen zwei
//! Scans das Gerät wechselt (das klappt auch dort, wo pro IP nur eine Antwort ankommt).

use std::collections::BTreeMap;
use std::net::Ipv4Addr;

use common::protocol::Host4;
use serde::Serialize;

use crate::store::Record;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Conflict {
    pub ip: Ipv4Addr,
    /// Alle MACs, die auf die IP geantwortet haben, sortiert.
    pub macs: Vec<String>,
}

/// IPs mit mindestens zwei verschiedenen MACs, nach IP sortiert.
pub fn conflicts(hosts: &[Host4]) -> Vec<Conflict> {
    let mut by_ip: BTreeMap<Ipv4Addr, Vec<String>> = BTreeMap::new();
    for h in hosts {
        let macs = by_ip.entry(h.ip).or_default();
        if !macs.contains(&h.mac) {
            macs.push(h.mac.clone());
        }
    }
    by_ip
        .into_iter()
        .filter(|(_, macs)| macs.len() > 1)
        .map(|(ip, mut macs)| {
            macs.sort();
            Conflict { ip, macs }
        })
        .collect()
}

/// Hatte im **vorigen** Scan (`last_scan`) ein anderes Gerät diese IP? Dann dessen Schlüssel.
pub fn jumped(prev: &BTreeMap<String, Record>, last_scan: &str, ip: Ipv4Addr, key: &str) -> Option<String> {
    if last_scan.is_empty() {
        return None;
    }
    prev.iter()
        .find(|(k, r)| k.as_str() != key && r.ip == Some(ip) && r.last_seen.as_str() >= last_scan)
        .map(|(k, _)| k.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(last: u8, mac: &str) -> Host4 {
        Host4 { ip: Ipv4Addr::new(192, 168, 1, last), mac: mac.into(), rtt_ms: None }
    }

    #[test]
    fn two_macs_one_ip() {
        let hosts = [h(5, "aa"), h(5, "bb"), h(5, "aa"), h(6, "cc")];
        assert_eq!(
            conflicts(&hosts),
            vec![Conflict { ip: Ipv4Addr::new(192, 168, 1, 5), macs: vec!["aa".into(), "bb".into()] }]
        );
        assert!(conflicts(&[h(5, "aa"), h(5, "aa")]).is_empty(), "gleiche MAC zweimal ist kein Konflikt");
    }

    fn rec(ip: u8, last_seen: &str) -> Record {
        Record { ip: Some(Ipv4Addr::new(192, 168, 1, ip)), last_seen: last_seen.into(), ..Default::default() }
    }

    #[test]
    fn ip_jumping_between_macs_is_conflict() {
        let mut prev = BTreeMap::new();
        prev.insert("aa".to_string(), rec(5, "2026-12-10 09:00"));
        prev.insert("cc".to_string(), rec(7, "2026-12-01 09:00"));
        let ip5 = Ipv4Addr::new(192, 168, 1, 5);
        assert_eq!(jumped(&prev, "2026-12-10 09:00", ip5, "bb"), Some("aa".into()));
        assert_eq!(jumped(&prev, "2026-12-10 09:00", ip5, "aa"), None, "dasselbe Gerät");
        assert_eq!(
            jumped(&prev, "2026-12-10 09:00", Ipv4Addr::new(192, 168, 1, 7), "bb"),
            None,
            "früher, nicht zuletzt"
        );
        assert_eq!(jumped(&prev, "", ip5, "bb"), None, "noch kein Scan");
    }
}
