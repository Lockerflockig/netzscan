//! Netzwerk-Infos ohne Sonderrechte: Default-Route, eigene Adresse, MAC, ARP-Cache.
//!
//! Plattformneutrale Teile stehen hier; das Auslesen des Systems in `linux.rs`
//! (`/proc`, `/sys`, `getifaddrs`) bzw. `windows.rs` (IP-Hilfs-API).

use std::net::Ipv4Addr;

use crate::Net4;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

/// Schnittstellen, die nie gescannt werden (VPN, Container, virtuelle Brücken …).
pub const SKIP_IFACE_PREFIXES: &[&str] =
    &["lo", "tun", "tap", "wg", "docker", "br-", "virbr", "veth", "ppp", "vnet", "zt", "tailscale"];

/// Netze mit kürzerem Präfix werden nicht ganz gescannt, sondern nur das eigene /24.
pub const MIN_PREFIX: u8 = 22;

pub fn is_skipped_iface(dev: &str) -> bool {
    SKIP_IFACE_PREFIXES.iter().any(|p| dev.starts_with(p))
}

/// MAC als `aa:bb:cc:dd:ee:ff`. Akzeptiert `:` oder `-` als Trenner, Groß/Klein egal.
pub fn normalize_mac(s: &str) -> Option<String> {
    let parts: Vec<&str> = s.trim().split([':', '-']).collect();
    if parts.len() != 6 || parts.iter().any(|p| p.len() != 2 || !p.chars().all(|c| c.is_ascii_hexdigit())) {
        return None;
    }
    Some(parts.join(":").to_ascii_lowercase())
}

/// Wandelt eine MAC in 6 Bytes um.
pub fn mac_bytes(mac: &str) -> Option<[u8; 6]> {
    let norm = normalize_mac(mac)?;
    let mut out = [0u8; 6];
    for (i, part) in norm.split(':').enumerate() {
        out[i] = u8::from_str_radix(part, 16).ok()?;
    }
    Some(out)
}

pub fn mac_string(b: &[u8; 6]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(":")
}

/// Das aktuelle Netz, so wie netscan es scannt.
#[derive(Debug, Clone, PartialEq)]
pub struct Current {
    pub dev: String,
    pub ip: Ipv4Addr,
    pub prefix: u8,
    pub net: Net4,
    pub gateway: Option<Ipv4Addr>,
    pub note: String,
}

/// Welches Netz gescannt wird: das eigene, bei mehr als 1024 Adressen nur das eigene /24.
pub fn scan_net(ip: Ipv4Addr, prefix: u8) -> (Net4, String) {
    let own = Net4::containing(ip, prefix.min(32)).expect("prefix <= 32");
    if prefix < MIN_PREFIX {
        let small = Net4::containing(ip, 24).expect("24 <= 32");
        (small, format!("Network {own} is very large – scanning only {small}."))
    } else if prefix >= 31 {
        (own, format!("Network {own} has no other hosts to scan."))
    } else {
        (own, String::new())
    }
}

/// Eine Netzwerkkarte, wie das System sie meldet (unter Windows aus `GetAdaptersAddresses`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    /// Name, wie er dem Nutzer gezeigt wird („Ethernet“, „WLAN“).
    pub dev: String,
    pub ipv4: Option<(Ipv4Addr, u8)>,
    pub mac: Option<String>,
    pub gateway: Option<Ipv4Addr>,
    pub metric: u32,
    pub up: bool,
    /// Ethernet oder WLAN – nur dort ist ein ARP-Scan sinnvoll (kein VPN, kein Loopback).
    pub lan: bool,
}

/// Die Karte, über die netscan scannt: verbunden, LAN/WLAN, mit IPv4-Adresse (kein Loopback)
/// und Default-Gateway; bei mehreren die mit der kleinsten Metrik.
pub fn pick_adapter(adapters: &[Adapter]) -> Option<&Adapter> {
    adapters
        .iter()
        .filter(|a| a.up && a.lan && a.gateway.is_some())
        .filter(|a| a.ipv4.is_some_and(|(ip, _)| !ip.is_loopback() && !ip.is_unspecified()))
        .min_by_key(|a| a.metric)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(dev: &str, ip: [u8; 4], gw: Option<[u8; 4]>, metric: u32) -> Adapter {
        Adapter {
            dev: dev.into(),
            ipv4: Some((Ipv4Addr::from(ip), 24)),
            mac: Some("3c:ec:ef:00:00:01".into()),
            gateway: gw.map(Ipv4Addr::from),
            metric,
            up: true,
            lan: true,
        }
    }

    #[test]
    fn pick_adapter_prefers_gateway_and_lowest_metric() {
        let mut vpn = adapter("VPN", [10, 8, 0, 2], Some([10, 8, 0, 1]), 1);
        vpn.lan = false;
        let mut down = adapter("Ethernet 2", [192, 168, 5, 2], Some([192, 168, 5, 1]), 2);
        down.up = false;
        let wifi = adapter("WLAN", [192, 168, 1, 50], Some([192, 168, 1, 1]), 50);
        let lan = adapter("Ethernet", [192, 168, 1, 40], Some([192, 168, 1, 1]), 25);
        let no_gw = adapter("vEthernet", [172, 20, 0, 1], None, 5);
        let list = [vpn, down, wifi, lan, no_gw];
        assert_eq!(pick_adapter(&list).map(|a| a.dev.as_str()), Some("Ethernet"));
    }

    #[test]
    fn pick_adapter_none_without_gateway() {
        let list = [adapter("Ethernet", [192, 168, 1, 40], None, 25), {
            let mut lo = adapter("Loopback", [127, 0, 0, 1], Some([127, 0, 0, 1]), 1);
            lo.ipv4 = Some((Ipv4Addr::LOCALHOST, 8));
            lo
        }];
        assert_eq!(pick_adapter(&list), None);
        let mut no_ip = adapter("Ethernet", [0, 0, 0, 0], Some([192, 168, 1, 1]), 1);
        no_ip.ipv4 = None;
        assert_eq!(pick_adapter(&[no_ip]), None);
    }

    #[test]
    fn mac_helpers() {
        assert_eq!(normalize_mac("B8-27-EB-12-34-56").as_deref(), Some("b8:27:eb:12:34:56"));
        assert_eq!(normalize_mac("b8:27:eb:12:34"), None);
        assert_eq!(normalize_mac("zz:27:eb:12:34:56"), None);
        let b = mac_bytes("b8:27:eb:12:34:56").unwrap();
        assert_eq!(b, [0xb8, 0x27, 0xeb, 0x12, 0x34, 0x56]);
        assert_eq!(mac_string(&b), "b8:27:eb:12:34:56");
    }

    #[test]
    fn large_networks_are_reduced() {
        let ip = Ipv4Addr::new(10, 1, 2, 3);
        assert_eq!(scan_net(ip, 24).0.to_string(), "10.1.2.0/24");
        assert_eq!(scan_net(ip, 22).0.to_string(), "10.1.0.0/22");
        let (n, note) = scan_net(ip, 16);
        assert_eq!(n.to_string(), "10.1.2.0/24");
        assert!(note.contains("10.1.0.0/16"));
    }
}
