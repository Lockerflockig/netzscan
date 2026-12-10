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

#[cfg(target_os = "linux")]
mod arp;
#[cfg(target_os = "linux")]
mod caps;
#[cfg(target_os = "linux")]
mod icmp6;
#[cfg(target_os = "linux")]
mod run;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    run::main()
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("netscan-probe is only used on Linux. On Windows, netscan scans without it.");
    std::process::ExitCode::FAILURE
}
