//! Ein Gerät, so wie es in der Tabelle und im Verlauf steht.

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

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
    /// Name aus DNS/mDNS/NetBIOS (ab Schritt 4).
    #[serde(default)]
    pub name: String,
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
    fn sort_key_puts_devices_without_ip_last() {
        let a = Device { ip: Some(Ipv4Addr::new(10, 0, 0, 20)), ..Default::default() };
        let b = Device { ip: Some(Ipv4Addr::new(10, 0, 0, 3)), ..Default::default() };
        let c = Device { mac: Some("aa:bb:cc:dd:ee:ff".into()), ..Default::default() };
        let mut v = [a.clone(), c.clone(), b.clone()];
        v.sort_by_key(Device::sort_key);
        assert_eq!(v, [b, a, c]);
    }
}
