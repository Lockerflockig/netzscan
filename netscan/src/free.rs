//! Freie IPv4-Adressen im Netz – nützlich, wenn feste IPs vergeben werden.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;

use common::Net4;
use serde::Serialize;

use crate::store::Record;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FreeIp {
    pub ip: Ipv4Addr,
    /// `None` = nie gesehen; sonst wann zuletzt ein (jetzt offline) Gerät diese IP hatte.
    pub last_seen: Option<String>,
}

/// Adressen ohne Gerät beim letzten Scan. Standard: nur nie gesehene; mit `all` auch die von
/// Geräten, die gerade offline sind (mit „zuletzt gesehen“). Eigene IP und Gateway nie.
pub fn free(
    net: &Net4,
    devices: &BTreeMap<String, Record>,
    last_scan: &str,
    own: Ipv4Addr,
    gateway: Option<Ipv4Addr>,
    all: bool,
) -> Vec<FreeIp> {
    let online = |r: &Record| !last_scan.is_empty() && r.last_seen.as_str() >= last_scan;
    net.hosts()
        .filter(|ip| *ip != own && Some(*ip) != gateway)
        .filter_map(|ip| {
            let holders: Vec<&Record> = devices.values().filter(|r| r.ip == Some(ip)).collect();
            if holders.is_empty() {
                return Some(FreeIp { ip, last_seen: None });
            }
            if !all || holders.iter().any(|r| online(r)) {
                return None;
            }
            let last = holders.iter().map(|r| r.last_seen.clone()).max();
            Some(FreeIp { ip, last_seen: last })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCAN: &str = "2026-12-10 09:00";

    fn net() -> Net4 {
        "192.168.1.0/29".parse().unwrap() // .1 – .6
    }

    fn ip(n: u8) -> Ipv4Addr {
        Ipv4Addr::new(192, 168, 1, n)
    }

    fn devices() -> BTreeMap<String, Record> {
        let r = |n, last: &str| Record { ip: Some(ip(n)), last_seen: last.into(), ..Default::default() };
        [("a".to_string(), r(3, SCAN)), ("b".to_string(), r(4, "2026-12-01 10:00"))].into_iter().collect()
    }

    #[test]
    fn never_seen_only_by_default() {
        let f = free(&net(), &devices(), SCAN, ip(2), Some(ip(1)), false);
        assert_eq!(f.iter().map(|x| x.ip).collect::<Vec<_>>(), vec![ip(5), ip(6)]);
        assert!(f.iter().all(|x| x.last_seen.is_none()));
    }

    #[test]
    fn all_includes_offline_with_last_seen() {
        let f = free(&net(), &devices(), SCAN, ip(2), Some(ip(1)), true);
        assert_eq!(f[0], FreeIp { ip: ip(4), last_seen: Some("2026-12-01 10:00".into()) });
        assert_eq!(f.len(), 3);
    }

    #[test]
    fn own_and_gateway_never_free() {
        let f = free(&net(), &BTreeMap::new(), "", ip(2), Some(ip(1)), true);
        assert!(!f.iter().any(|x| x.ip == ip(1) || x.ip == ip(2)));
        assert_eq!(f.len(), 4);
    }
}
