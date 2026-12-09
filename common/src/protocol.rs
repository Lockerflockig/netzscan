//! Protokoll zwischen `netscan-probe` (sendet) und `netscan` (liest).
//!
//! Der Probe schreibt pro Ereignis **eine JSON-Zeile** auf stdout, sofort, damit netscan
//! Geräte schon während des Scans anzeigen oder bei `find --first` früh abbrechen kann:
//!
//! ```text
//! {"type":"net","dev":"wlan0","ip":"192.168.178.20",...}
//! {"type":"host","ip":"192.168.178.1","mac":"3c:a6:2f:00:11:22","rtt_ms":1.4}
//! {"type":"host6","ip6":"fe80::3ea6:2fff:fe00:1122","mac":"3c:a6:2f:00:11:22"}
//! {"type":"done","skipped":0,"gateway_mac":"3c:a6:2f:00:11:22"}
//! ```
//!
//! Auf stdin nimmt der Probe optional eine JSON-Liste von IPv4-Adressen entgegen, die er
//! **nicht** scannen soll. Er prüft jede Adresse streng (siehe [`MAX_EXCLUDE`]).

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

use crate::Net4;

/// Höchstens so viele Adressen werden von stdin übernommen.
pub const MAX_EXCLUDE: usize = 4096;
/// Höchstens so viele Bytes liest der Probe von stdin.
pub const MAX_STDIN: usize = 64 * 1024;

/// Die gescannte Schnittstelle und das Netz.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetInfo {
    pub dev: String,
    pub ip: Ipv4Addr,
    pub mac: Option<String>,
    /// Präfix der eigenen Adresse, z. B. 24.
    pub prefix: u8,
    /// Das tatsächlich gescannte Netz (bei sehr großen Netzen nur das eigene /24).
    pub net: Net4,
    pub gateway: Option<Ipv4Addr>,
    /// Hinweis für die Anzeige, z. B. dass ein großes Netz verkleinert wurde. Sonst leer.
    #[serde(default)]
    pub note: String,
    /// Eigene IPv6-Adressen auf dieser Schnittstelle.
    #[serde(default)]
    pub ip6: Vec<Ipv6Addr>,
}

/// Ein Gerät, das auf die ARP-Anfrage geantwortet hat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Host4 {
    pub ip: Ipv4Addr,
    /// Kleingeschrieben, mit Doppelpunkten: `b8:27:eb:12:34:56`.
    pub mac: String,
    pub rtt_ms: Option<f32>,
}

/// Ein Gerät, das auf das IPv6-Echo an alle Knoten (ff02::1) geantwortet hat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Host6 {
    pub ip6: Ipv6Addr,
    /// Absender-MAC des Antwortpakets, kleingeschrieben mit Doppelpunkten.
    pub mac: String,
}

/// Ein Ereignis = eine Zeile auf stdout des Probe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ProbeEvent {
    Net(NetInfo),
    Host(Host4),
    Host6(Host6),
    Done {
        /// Anzahl der ausgeschlossenen (nicht gescannten) Adressen.
        skipped: usize,
        gateway_mac: Option<String>,
    },
    Error {
        msg: String,
    },
}

impl ProbeEvent {
    pub fn to_line(&self) -> String {
        serde_json::to_string(self).expect("ProbeEvent is always serializable")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_roundtrip_as_tagged_json() {
        let host = ProbeEvent::Host(Host4 {
            ip: "10.0.0.7".parse().unwrap(),
            mac: "aa:bb:cc:dd:ee:ff".into(),
            rtt_ms: Some(1.5),
        });
        let line = host.to_line();
        assert!(line.starts_with(r#"{"type":"host","ip":"10.0.0.7""#), "{line}");
        assert_eq!(serde_json::from_str::<ProbeEvent>(&line).unwrap(), host);

        let h6 = ProbeEvent::Host6(Host6 { ip6: "fe80::1".parse().unwrap(), mac: "aa:bb:cc:dd:ee:ff".into() });
        assert_eq!(h6.to_line(), r#"{"type":"host6","ip6":"fe80::1","mac":"aa:bb:cc:dd:ee:ff"}"#);
        assert_eq!(serde_json::from_str::<ProbeEvent>(&h6.to_line()).unwrap(), h6);

        let err = ProbeEvent::Error { msg: "x".into() };
        assert_eq!(err.to_line(), r#"{"type":"error","msg":"x"}"#);
    }
}
