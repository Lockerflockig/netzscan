//! Ein Gerät, so wie es in der Tabelle und im Verlauf steht.

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

/// Sortierung der Tabelle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum SortKey {
    #[default]
    Ip,
    Mac,
    Vendor,
    Name,
    /// Antwortzeit
    Rtt,
    /// zuerst gesehen (neueste zuerst)
    Seen,
}

impl SortKey {
    pub const ALL: [SortKey; 6] =
        [SortKey::Ip, SortKey::Mac, SortKey::Vendor, SortKey::Name, SortKey::Rtt, SortKey::Seen];

    pub fn name(self) -> &'static str {
        match self {
            SortKey::Ip => "IP",
            SortKey::Mac => "MAC",
            SortKey::Vendor => "vendor",
            SortKey::Name => "name",
            SortKey::Rtt => "response time",
            SortKey::Seen => "first seen",
        }
    }

    pub fn next(self) -> SortKey {
        let i = SortKey::ALL.iter().position(|k| *k == self).unwrap_or(0);
        SortKey::ALL[(i + 1) % SortKey::ALL.len()]
    }
}

/// Sortiert Geräte; bei Gleichstand nach IP.
pub fn sort_devices(devices: &mut [Device], key: SortKey) {
    devices.sort_by(|a, b| {
        let primary = match key {
            SortKey::Ip => std::cmp::Ordering::Equal,
            SortKey::Mac => a.mac.cmp(&b.mac),
            SortKey::Vendor => blank_last(&a.vendor, &b.vendor),
            SortKey::Name => blank_last(a.label(), b.label()),
            SortKey::Rtt => a.rtt_ms.unwrap_or(f32::MAX).total_cmp(&b.rtt_ms.unwrap_or(f32::MAX)),
            SortKey::Seen => b.first_seen.cmp(&a.first_seen),
        };
        primary.then_with(|| a.sort_key().cmp(&b.sort_key()))
    });
}

fn blank_last(a: &str, b: &str) -> std::cmp::Ordering {
    (a.is_empty(), a.to_lowercase()).cmp(&(b.is_empty(), b.to_lowercase()))
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Device {
    /// IPv4-Adresse. `None` bei Geräten, die nur per IPv6 antworten (ab Schritt 6).
    pub ip: Option<Ipv4Addr>,
    /// MAC-Adresse, kleingeschrieben mit Doppelpunkten: `b8:27:eb:12:34:56`.
    pub mac: Option<String>,
    #[serde(default)]
    pub ip6: Vec<Ipv6Addr>,
    /// Hersteller, voller Name (die Tabelle kürzt ihn).
    #[serde(default)]
    pub vendor: String,
    /// Name aus DNS/mDNS/NetBIOS.
    #[serde(default)]
    pub name: String,
    /// Eigener Name (`netscan alias set`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub alias: String,
    /// Antwortzeit in Millisekunden.
    pub rtt_ms: Option<f32>,
    /// Wann zum ersten Mal in diesem Netz gesehen (`2026-12-08 14:03`).
    #[serde(default)]
    pub first_seen: String,
    /// Das ist der eigene Rechner.
    #[serde(default)]
    pub own: bool,
    /// Das ist der Router/Gateway.
    #[serde(default)]
    pub gateway: bool,
    /// Zum ersten Mal in diesem Netz gesehen (nicht beim allerersten Scan eines Netzes).
    #[serde(default)]
    pub new: bool,
    /// Steht auf der Ignore-Liste.
    #[serde(default)]
    pub ignored: bool,
    /// Bekannt, aber beim letzten Scan nicht gefunden.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub offline: bool,
    /// Ein anderes Gerät hat dieselbe IPv4-Adresse (siehe [`crate::conflict`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub conflict: bool,
}

impl Device {
    /// Woran ein Gerät wiedererkannt wird: die MAC, ohne MAC die IP.
    pub fn ident(&self) -> String {
        match (&self.mac, self.ip) {
            (Some(mac), _) => mac.clone(),
            (None, Some(ip)) => ip.to_string(),
            (None, None) => String::new(),
        }
    }

    /// Anzeigename: eigener Name (Alias), sonst der aufgelöste Name.
    pub fn label(&self) -> &str {
        if self.alias.is_empty() { &self.name } else { &self.alias }
    }

    /// Nur per IPv6 erreichbar.
    pub fn ipv6_only(&self) -> bool {
        self.ip.is_none() && !self.ip6.is_empty()
    }

    /// Die aussagekräftigste IPv6-Adresse: global vor ULA (fd00::/8) vor link-lokal.
    pub fn best_ip6(&self) -> Option<Ipv6Addr> {
        let rank = |a: &Ipv6Addr| {
            let s = a.segments()[0];
            if s & 0xffc0 == 0xfe80 {
                2
            } else if s & 0xfe00 == 0xfc00 {
                1
            } else {
                0
            }
        };
        self.ip6.iter().copied().min_by_key(rank)
    }

    /// Sortierung: zuerst nach IP aufsteigend, Geräte ohne IPv4 ans Ende.
    pub fn sort_key(&self) -> (bool, Option<Ipv4Addr>, String) {
        (self.ip.is_none(), self.ip, self.ident())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ident_prefers_mac() {
        let mut d = Device {
            ip: Some(Ipv4Addr::new(10, 0, 0, 5)),
            mac: Some("aa:bb:cc:dd:ee:ff".into()),
            ..Default::default()
        };
        assert_eq!(d.ident(), "aa:bb:cc:dd:ee:ff");
        d.mac = None;
        assert_eq!(d.ident(), "10.0.0.5");
    }

    #[test]
    fn sorting() {
        let mut v = vec![
            Device {
                ip: Some(Ipv4Addr::new(10, 0, 0, 9)),
                vendor: "Apple".into(),
                rtt_ms: Some(3.0),
                ..Default::default()
            },
            Device { ip: Some(Ipv4Addr::new(10, 0, 0, 2)), vendor: String::new(), rtt_ms: None, ..Default::default() },
            Device {
                ip: Some(Ipv4Addr::new(10, 0, 0, 5)),
                vendor: "AVM".into(),
                rtt_ms: Some(1.0),
                ..Default::default()
            },
        ];
        let ips = |v: &[Device]| v.iter().map(|d| d.ip.unwrap().octets()[3]).collect::<Vec<_>>();
        sort_devices(&mut v, SortKey::Ip);
        assert_eq!(ips(&v), [2, 5, 9]);
        sort_devices(&mut v, SortKey::Vendor);
        assert_eq!(ips(&v), [9, 5, 2], "leere Hersteller ans Ende");
        sort_devices(&mut v, SortKey::Rtt);
        assert_eq!(ips(&v), [5, 9, 2]);
        assert_eq!(SortKey::Seen.next(), SortKey::Ip);
    }

    #[test]
    fn best_ipv6_prefers_global() {
        let d = Device {
            ip6: vec!["fe80::1".parse().unwrap(), "fd00::5".parse().unwrap(), "2001:db8::7".parse().unwrap()],
            ..Default::default()
        };
        assert_eq!(d.best_ip6(), Some("2001:db8::7".parse().unwrap()));
        assert!(d.ipv6_only());
        let d = Device { ip6: vec!["fe80::1".parse().unwrap(), "fd00::5".parse().unwrap()], ..Default::default() };
        assert_eq!(d.best_ip6(), Some("fd00::5".parse().unwrap()));
    }

    #[test]
    fn sort_key_puts_devices_without_ip_last() {
        let a = Device { ip: Some(Ipv4Addr::new(10, 0, 0, 20)), ..Default::default() };
        let b = Device { ip: Some(Ipv4Addr::new(10, 0, 0, 3)), ..Default::default() };
        let c = Device { mac: Some("aa:bb:cc:dd:ee:ff".into()), ..Default::default() };
        let mut v = [a.clone(), c.clone(), b.clone()];
        v.sort_by_key(Device::sort_key);
        assert_eq!(v, [b, a, c]);
    }
}
