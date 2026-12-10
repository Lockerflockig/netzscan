//! Windows: Netzwerkkarten aus `GetAdaptersAddresses`, ARP-Cache aus `GetIpNetTable2`.
//!
//! Alles ohne Administratorrechte und ohne Npcap.

use std::net::{Ipv4Addr, Ipv6Addr};

use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    GetAdaptersAddresses, GetIpNetTable2, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, IP_ADAPTER_ADDRESSES_LH,
    MIB_IPNET_TABLE2,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, NlnsDelay, NlnsPermanent, NlnsProbe, NlnsReachable, NlnsStale, SOCKADDR_IN, SOCKET_ADDRESS,
};
use windows_sys::Win32::System::SystemInformation::{ComputerNameDnsHostname, GetComputerNameExW};

use super::{Adapter, Current, mac_string, pick_adapter, scan_net};

/// IPv4-Adresse aus einer `SOCKET_ADDRESS`, falls es eine ist.
///
/// SAFETY: `sa.lpSockaddr` ist null oder zeigt auf eine gültige Adresse der angegebenen Länge.
unsafe fn ipv4_from(sa: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    if sa.lpSockaddr.is_null() || (sa.iSockaddrLength as usize) < size_of::<SOCKADDR_IN>() {
        return None;
    }
    // SAFETY: siehe oben; die Länge reicht für sockaddr_in.
    unsafe {
        if (*sa.lpSockaddr).sa_family != AF_INET {
            return None;
        }
        let sin = &*(sa.lpSockaddr as *const SOCKADDR_IN);
        Some(Ipv4Addr::from(u32::from_be(sin.sin_addr.S_un.S_addr)))
    }
}

/// UTF-16-Zeichenkette mit Null am Ende.
///
/// SAFETY: `p` ist null oder zeigt auf eine nullterminierte UTF-16-Zeichenkette.
unsafe fn wide(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    // SAFETY: siehe oben.
    unsafe {
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

/// Alle Netzwerkkarten mit IPv4-Adresse, Gateway und Metrik.
pub fn adapters() -> Vec<Adapter> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 16 * 1024;
    // u64 für die Ausrichtung der Strukturen im Puffer.
    let mut buf: Vec<u64> = Vec::new();
    let mut ok = false;
    for _ in 0..3 {
        buf = vec![0u64; (size as usize).div_ceil(8)];
        // SAFETY: Puffer mit `size` Bytes; die Funktion schreibt höchstens so viel und meldet sonst
        // ERROR_BUFFER_OVERFLOW mit der nötigen Größe.
        let rc = unsafe {
            GetAdaptersAddresses(AF_INET as u32, flags, std::ptr::null(), buf.as_mut_ptr().cast(), &mut size)
        };
        if rc == NO_ERROR {
            ok = true;
            break;
        }
        if rc != ERROR_BUFFER_OVERFLOW {
            return Vec::new();
        }
    }
    if !ok {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut cur = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    // SAFETY: Die Liste liegt vollständig in `buf`, das bis zum Ende dieser Funktion lebt;
    // alle Zeiger werden vor dem Lesen auf null geprüft.
    unsafe {
        while !cur.is_null() {
            let a = &*cur;
            cur = a.Next;
            let mut ipv4 = None;
            let mut uni = a.FirstUnicastAddress;
            while !uni.is_null() && ipv4.is_none() {
                let u = &*uni;
                ipv4 = ipv4_from(&u.Address).map(|ip| (ip, u.OnLinkPrefixLength.min(32)));
                uni = u.Next;
            }
            let mut gateway = None;
            let mut gw = a.FirstGatewayAddress;
            while !gw.is_null() && gateway.is_none() {
                gateway = ipv4_from(&(*gw).Address).filter(|ip| !ip.is_unspecified());
                gw = (*gw).Next;
            }
            let mac = (a.PhysicalAddressLength == 6).then(|| {
                let mut b = [0u8; 6];
                b.copy_from_slice(&a.PhysicalAddress[..6]);
                mac_string(&b)
            });
            out.push(Adapter {
                dev: wide(a.FriendlyName),
                ipv4,
                mac: mac.filter(|m| m != "00:00:00:00:00:00"),
                gateway,
                metric: a.Ipv4Metric,
                up: a.OperStatus == IfOperStatusUp,
                lan: a.IfType == IF_TYPE_ETHERNET_CSMACD || a.IfType == IF_TYPE_IEEE80211,
            });
        }
    }
    out
}

/// Ermittelt Netzwerkkarte, Adresse und zu scannendes Netz.
pub fn detect() -> Result<Current, String> {
    let all = adapters();
    let a = pick_adapter(&all).ok_or("No network connection (no default gateway via LAN/Wi-Fi).")?;
    let (ip, prefix) = a.ipv4.ok_or_else(|| format!("Adapter {} has no IPv4 address.", a.dev))?;
    let (net, note) = scan_net(ip, prefix);
    Ok(Current { dev: a.dev.clone(), ip, prefix, net, gateway: a.gateway, note })
}

/// MAC-Adresse der Netzwerkkarte (Name wie in [`Current::dev`]).
pub fn mac_of(dev: &str) -> Option<String> {
    adapters().into_iter().find(|a| a.dev == dev).and_then(|a| a.mac)
}

/// Sucht die MAC einer IP im ARP-Cache von Windows. Nur bestätigte Einträge.
pub fn arp_cache_mac(ip: Ipv4Addr) -> Option<String> {
    let mut table: *mut MIB_IPNET_TABLE2 = std::ptr::null_mut();
    // SAFETY: Windows legt die Tabelle an; sie wird unten mit FreeMibTable freigegeben.
    if unsafe { GetIpNetTable2(AF_INET, &mut table) } != NO_ERROR || table.is_null() {
        return None;
    }
    let mut found = None;
    // SAFETY: `table` ist gültig, `NumEntries` Zeilen folgen direkt auf den Kopf.
    unsafe {
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        for r in rows {
            if r.Address.si_family != AF_INET
                || Ipv4Addr::from(u32::from_be(r.Address.Ipv4.sin_addr.S_un.S_addr)) != ip
                || r.PhysicalAddressLength != 6
                || ![NlnsReachable, NlnsStale, NlnsDelay, NlnsProbe, NlnsPermanent].contains(&r.State)
            {
                continue;
            }
            let mut b = [0u8; 6];
            b.copy_from_slice(&r.PhysicalAddress[..6]);
            let mac = mac_string(&b);
            if mac != "00:00:00:00:00:00" && mac != "ff:ff:ff:ff:ff:ff" {
                found = Some(mac);
                break;
            }
        }
        FreeMibTable(table.cast());
    }
    found
}

/// Bekannte IPv6-Nachbarn (Adresse, MAC) aus der Nachbartabelle von Windows.
/// Ohne Multicast- und unspezifizierte Adressen.
pub fn neighbors6() -> Vec<(Ipv6Addr, String)> {
    let mut table: *mut MIB_IPNET_TABLE2 = std::ptr::null_mut();
    // SAFETY: wie bei arp_cache_mac.
    if unsafe { GetIpNetTable2(AF_INET6, &mut table) } != NO_ERROR || table.is_null() {
        return Vec::new();
    }
    let mut out = Vec::new();
    // SAFETY: wie bei arp_cache_mac; AF_INET6-Zeilen enthalten eine SOCKADDR_IN6.
    unsafe {
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        for r in rows {
            if r.Address.si_family != AF_INET6
                || r.PhysicalAddressLength != 6
                || ![NlnsReachable, NlnsStale, NlnsDelay, NlnsProbe, NlnsPermanent].contains(&r.State)
            {
                continue;
            }
            let ip = Ipv6Addr::from(r.Address.Ipv6.sin6_addr.u.Byte);
            if ip.is_multicast() || ip.is_unspecified() {
                continue;
            }
            let mut b = [0u8; 6];
            b.copy_from_slice(&r.PhysicalAddress[..6]);
            let mac = mac_string(&b);
            if mac != "00:00:00:00:00:00" && !mac.starts_with("33:33:") {
                out.push((ip, mac));
            }
        }
        FreeMibTable(table.cast());
    }
    out
}

/// Name dieses Rechners (DNS-Hostname, wie `hostname` ihn zeigt).
pub fn hostname() -> String {
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    // SAFETY: Puffer mit `len` Zeichen; bei Erfolg steht in `len` die Länge ohne Null.
    if unsafe { GetComputerNameExW(ComputerNameDnsHostname, buf.as_mut_ptr(), &mut len) } == 0 {
        return std::env::var("COMPUTERNAME").unwrap_or_default();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}
