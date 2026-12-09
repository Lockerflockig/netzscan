//! netscan-probe – der Teil von netscan mit Sonderrechten.
//!
//! Läuft mit genau einer Fähigkeit, `cap_net_raw` (per `setcap` vom Installer gesetzt),
//! und darf nur von der Gruppe `netscan` ausgeführt werden. Damit das so harmlos wie möglich
//! bleibt:
//!
//! - **keine Argumente** (außer `--version`), keine Umgebungsvariablen, keine Konfiguration;
//!   Schnittstelle und Netz ermittelt der Probe selbst – er scannt nur das eigene Netz.
//! - direkt nach dem Öffnen des Raw-Sockets werden **alle Fähigkeiten abgegeben**.
//! - die Ausschlussliste von stdin wird streng geprüft; sie kann den Scan nur verkleinern.
//!
//! Gescannt wird per ARP (IPv4) und parallel per ICMPv6-Echo an alle Knoten (IPv6, siehe `icmp6`).
//!
//! Ausgabe: eine JSON-Zeile pro Ereignis, siehe `common::protocol`.

mod arp;
mod caps;
mod icmp6;

use std::collections::BTreeSet;
use std::io::{self, IsTerminal, Read};
use std::net::Ipv4Addr;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use common::netinfo::{self, Current};
use common::protocol::{Host4, Host6, MAX_EXCLUDE, MAX_STDIN, NetInfo, ProbeEvent};

/// So lange wird auf IPv6-Antworten gewartet (läuft parallel zum ARP-Scan).
const IPV6_WINDOW: Duration = Duration::from_millis(2500);

fn emit(ev: &ProbeEvent) {
    // println! leert den Puffer nach jeder Zeile (stdout ist zeilengepuffert).
    println!("{}", ev.to_line());
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!("netscan-probe {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if !args.is_empty() {
        emit(&ProbeEvent::Error { msg: "netscan-probe takes no arguments.".into() });
        return ExitCode::from(2);
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            emit(&ProbeEvent::Error { msg });
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let cur = netinfo::detect()?;
    if !netinfo::is_ethernet(&cur.dev) {
        return Err(format!("Interface {} is not Ethernet/Wi-Fi – ARP scan not possible.", cur.dev));
    }
    let mac = netinfo::mac_of(&cur.dev).ok_or_else(|| format!("Interface {} has no MAC address.", cur.dev))?;
    let mac_b = netinfo::mac_bytes(&mac).ok_or("Invalid MAC address of the own interface.")?;
    let ifindex = netinfo::ifindex_of(&cur.dev).ok_or_else(|| format!("Interface {} not found.", cur.dev))?;

    let sock = arp::ArpSocket::open(ifindex, mac_b, cur.ip).map_err(|e| match e.raw_os_error() {
        Some(libc::EPERM) | Some(libc::EACCES) => {
            "netscan-probe lacks the capability cap_net_raw – check the installation: cargo xtask check".to_string()
        }
        _ => format!("Cannot open raw socket: {e}"),
    })?;
    // IPv6 ist optional: ohne IPv6-Adresse oder ohne IPv6 im Kernel wird es übersprungen.
    let addrs6 = netinfo::ipv6_of(&cur.dev);
    let icmp6 = if addrs6.is_empty() { None } else { icmp6::Icmp6::open(ifindex, mac_b, &addrs6).ok() };
    // Ab hier braucht der Probe keine Sonderrechte mehr. (Threads, die danach starten,
    // erben die abgegebenen Rechte.)
    caps::drop_all().map_err(|e| format!("Cannot drop capabilities: {e}"))?;

    let exclude = read_exclusions(&cur);
    emit(&ProbeEvent::Net(NetInfo {
        dev: cur.dev.clone(),
        ip: cur.ip,
        mac: Some(mac),
        prefix: cur.prefix,
        net: cur.net,
        gateway: cur.gateway,
        note: cur.note.clone(),
        ip6: addrs6.iter().map(|(a, _)| *a).collect(),
    }));

    let targets: Vec<Ipv4Addr> = cur.net.hosts().filter(|ip| *ip != cur.ip && !exclude.contains(ip)).collect();
    let mut gateway_mac = None;
    let ipv6_deadline = Instant::now() + IPV6_WINDOW;
    std::thread::scope(|scope| {
        if let Some(i6) = &icmp6 {
            scope.spawn(move || {
                // Fehler beim IPv6-Teil beenden nur diesen Teil, nicht den Scan.
                let _ = i6.scan(ipv6_deadline, |ip6, mac| {
                    emit(&ProbeEvent::Host6(Host6 { ip6, mac: netinfo::mac_string(&mac) }));
                });
            });
        }
        arp::scan(&sock, &targets, |ip, mac, rtt| {
            let mac = netinfo::mac_string(&mac);
            if Some(ip) == cur.gateway {
                gateway_mac = Some(mac.clone());
            }
            emit(&ProbeEvent::Host(Host4 { ip, mac, rtt_ms: Some((rtt * 100.0).round() / 100.0) }));
        })
        .map_err(|e| format!("ARP scan failed: {e}"))
    })?;

    if gateway_mac.is_none() {
        gateway_mac = cur.gateway.and_then(netinfo::arp_cache_mac);
    }
    emit(&ProbeEvent::Done { skipped: exclude.len(), gateway_mac });
    Ok(())
}

/// Liest optional eine JSON-Liste auszuschließender IPv4-Adressen von stdin.
/// Übernommen werden nur einzelne Adressen im gescannten Netz (nicht die eigene).
fn read_exclusions(cur: &Current) -> BTreeSet<Ipv4Addr> {
    let mut out = BTreeSet::new();
    let stdin = io::stdin();
    if stdin.is_terminal() {
        return out;
    }
    let mut raw = Vec::new();
    if stdin.lock().take(MAX_STDIN as u64).read_to_end(&mut raw).is_err() {
        return out;
    }
    let Ok(list) = serde_json::from_slice::<Vec<serde_json::Value>>(&raw) else {
        return out;
    };
    for item in list.iter().take(MAX_EXCLUDE) {
        if let Some(ip) = item.as_str().and_then(|s| s.parse::<Ipv4Addr>().ok())
            && cur.net.contains(ip)
            && ip != cur.ip
        {
            out.insert(ip);
        }
    }
    out
}
