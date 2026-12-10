//! Linux: `/proc/net/route`, `/proc/net/arp`, `/sys/class/net/<dev>/…` und `getifaddrs()`.
//! Das funktioniert auf allen Linux-Distros gleich, ohne `ip`/iproute2.

use std::ffi::CStr;
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};

use super::{Current, is_skipped_iface, normalize_mac, scan_net};

/// Eine Default-Route aus `/proc/net/route`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultRoute {
    pub dev: String,
    pub gateway: Option<Ipv4Addr>,
    pub metric: u32,
}

/// Liest alle aktiven Default-Routen aus dem Text von `/proc/net/route`.
///
/// Die Adressen stehen dort als Hex-Zahl in der Byte-Reihenfolge des Netzes, so wie sie im
/// Speicher liegt – deshalb `to_ne_bytes()`.
pub fn parse_proc_route(text: &str) -> Vec<DefaultRoute> {
    const RTF_UP: u32 = 0x1;
    let mut routes = Vec::new();
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 8 {
            continue;
        }
        let hex = |s: &str| u32::from_str_radix(s, 16).ok();
        let (Some(dest), Some(gw), Some(flags), Some(mask)) = (hex(f[1]), hex(f[2]), hex(f[3]), hex(f[7])) else {
            continue;
        };
        if dest != 0 || mask != 0 || flags & RTF_UP == 0 {
            continue;
        }
        routes.push(DefaultRoute {
            dev: f[0].to_string(),
            gateway: (gw != 0).then(|| Ipv4Addr::from(gw.to_ne_bytes())),
            metric: f[6].parse().unwrap_or(0),
        });
    }
    routes
}

/// Die beste Default-Route über eine echte LAN/WLAN-Schnittstelle (kleinste Metrik).
pub fn default_route() -> Option<DefaultRoute> {
    let text = fs::read_to_string("/proc/net/route").ok()?;
    parse_proc_route(&text).into_iter().filter(|r| !is_skipped_iface(&r.dev)).min_by_key(|r| r.metric)
}

/// Erste IPv4-Adresse und Präfixlänge einer Schnittstelle.
pub fn ipv4_of(dev: &str) -> Option<(Ipv4Addr, u8)> {
    let mut found = None;
    // SAFETY: getifaddrs liefert eine verkettete Liste, die bis freeifaddrs gültig bleibt.
    // Alle Zeiger werden vor dem Lesen auf null geprüft, AF_INET-Adressen sind sockaddr_in.
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 {
            return None;
        }
        let mut cur = list;
        while !cur.is_null() {
            let ifa = &*cur;
            cur = ifa.ifa_next;
            if ifa.ifa_addr.is_null() || ifa.ifa_name.is_null() {
                continue;
            }
            if i32::from((*ifa.ifa_addr).sa_family) != libc::AF_INET {
                continue;
            }
            if CStr::from_ptr(ifa.ifa_name).to_bytes() != dev.as_bytes() {
                continue;
            }
            let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
            let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
            let prefix = if ifa.ifa_netmask.is_null() {
                32
            } else {
                let m = &*(ifa.ifa_netmask as *const libc::sockaddr_in);
                u32::from_be(m.sin_addr.s_addr).count_ones() as u8
            };
            found = Some((ip, prefix));
            break;
        }
        libc::freeifaddrs(list);
    }
    found
}

/// Alle IPv6-Adressen einer Schnittstelle mit Scope-ID (für link-lokale Adressen nötig).
pub fn ipv6_of(dev: &str) -> Vec<(Ipv6Addr, u32)> {
    let mut found = Vec::new();
    // SAFETY: wie bei ipv4_of; AF_INET6-Adressen sind sockaddr_in6.
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 {
            return found;
        }
        let mut cur = list;
        while !cur.is_null() {
            let ifa = &*cur;
            cur = ifa.ifa_next;
            if ifa.ifa_addr.is_null()
                || ifa.ifa_name.is_null()
                || i32::from((*ifa.ifa_addr).sa_family) != libc::AF_INET6
                || CStr::from_ptr(ifa.ifa_name).to_bytes() != dev.as_bytes()
            {
                continue;
            }
            let sin6 = &*(ifa.ifa_addr as *const libc::sockaddr_in6);
            found.push((Ipv6Addr::from(sin6.sin6_addr.s6_addr), sin6.sin6_scope_id));
        }
        libc::freeifaddrs(list);
    }
    found
}

fn sysfs(dev: &str, file: &str) -> Option<String> {
    // Schnittstellennamen enthalten nie '/', trotzdem absichern.
    if dev.is_empty() || dev.contains('/') || dev.starts_with('.') {
        return None;
    }
    fs::read_to_string(format!("/sys/class/net/{dev}/{file}")).ok().map(|s| s.trim().to_string())
}

/// MAC-Adresse der Schnittstelle, kleingeschrieben. `None` ohne Hardware-Adresse.
pub fn mac_of(dev: &str) -> Option<String> {
    let mac = normalize_mac(&sysfs(dev, "address")?)?;
    (mac != "00:00:00:00:00:00").then_some(mac)
}

pub fn ifindex_of(dev: &str) -> Option<i32> {
    sysfs(dev, "ifindex")?.parse().ok()
}

/// `true` bei Ethernet und WLAN (ARPHRD_ETHER = 1) – nur dort ist ein ARP-Scan möglich.
pub fn is_ethernet(dev: &str) -> bool {
    sysfs(dev, "type").as_deref() == Some("1")
}

/// Sucht die MAC einer IP im ARP-Cache (Text von `/proc/net/arp`). Nur vollständige Einträge.
pub fn parse_proc_arp(text: &str, ip: Ipv4Addr) -> Option<String> {
    const ATF_COM: u32 = 0x2;
    text.lines().skip(1).find_map(|line| {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 4 || f[0].parse::<Ipv4Addr>().ok()? != ip {
            return None;
        }
        let flags = u32::from_str_radix(f[2].trim_start_matches("0x"), 16).ok()?;
        if flags & ATF_COM == 0 {
            return None;
        }
        normalize_mac(f[3]).filter(|m| m != "00:00:00:00:00:00")
    })
}

pub fn arp_cache_mac(ip: Ipv4Addr) -> Option<String> {
    parse_proc_arp(&fs::read_to_string("/proc/net/arp").ok()?, ip)
}

/// Ermittelt Schnittstelle, Adresse und zu scannendes Netz.
pub fn detect() -> Result<Current, String> {
    let route = default_route().ok_or("No network connection (no default route via LAN/Wi-Fi).")?;
    let (ip, prefix) = ipv4_of(&route.dev).ok_or_else(|| format!("Interface {} has no IPv4 address.", route.dev))?;
    let (net, note) = scan_net(ip, prefix);
    Ok(Current { dev: route.dev, ip, prefix, net, gateway: route.gateway, note })
}

/// Name dieses Rechners.
pub fn hostname() -> String {
    fs::read_to_string("/proc/sys/kernel/hostname").map(|s| s.trim().to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTE: &str = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
wlan0\t00000000\t01B2A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0
eth0\t00000000\t0100A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0
wlan0\t00B2A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0
tun0\t00000000\t00000000\t0001\t0\t0\t50\t00000000\t0\t0\t0
";

    #[test]
    fn parses_default_routes() {
        let r = parse_proc_route(ROUTE);
        assert_eq!(r.len(), 3);
        if cfg!(target_endian = "little") {
            assert_eq!(r[0].gateway, Some(Ipv4Addr::new(192, 168, 178, 1)));
            assert_eq!(r[1].gateway, Some(Ipv4Addr::new(192, 168, 0, 1)));
        }
        assert_eq!(r[1].metric, 100);
        assert_eq!(r[2].gateway, None);
        let best = r.into_iter().filter(|r| !is_skipped_iface(&r.dev)).min_by_key(|r| r.metric).unwrap();
        assert_eq!(best.dev, "eth0");
    }

    #[test]
    fn parses_arp_cache() {
        let arp = "IP address       HW type     Flags       HW address            Mask     Device
192.168.178.1    0x1         0x2         3C:A6:2F:00:11:22     *        wlan0
192.168.178.9    0x1         0x0         00:00:00:00:00:00     *        wlan0
";
        assert_eq!(parse_proc_arp(arp, Ipv4Addr::new(192, 168, 178, 1)).as_deref(), Some("3c:a6:2f:00:11:22"));
        assert_eq!(parse_proc_arp(arp, Ipv4Addr::new(192, 168, 178, 9)), None);
        assert_eq!(parse_proc_arp(arp, Ipv4Addr::new(10, 0, 0, 1)), None);
    }
}
