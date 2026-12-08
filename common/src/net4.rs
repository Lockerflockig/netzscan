//! IPv4-Netz wie `192.168.178.0/24`.

use std::fmt;
use std::net::Ipv4Addr;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Ein IPv4-Netz. `addr` ist immer die Netzadresse (Hostteil = 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Net4 {
    addr: Ipv4Addr,
    prefix: u8,
}

impl Net4 {
    /// Netz, in dem `ip` mit der Präfixlänge `prefix` liegt. `None` bei `prefix > 32`.
    pub fn containing(ip: Ipv4Addr, prefix: u8) -> Option<Net4> {
        (prefix <= 32).then(|| Net4 { addr: Ipv4Addr::from(u32::from(ip) & mask(prefix)), prefix })
    }

    pub fn addr(&self) -> Ipv4Addr {
        self.addr
    }

    pub fn prefix(&self) -> u8 {
        self.prefix
    }

    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        u32::from(ip) & mask(self.prefix) == u32::from(self.addr)
    }

    /// Alle Host-Adressen. Bei /0–/30 ohne Netz- und Broadcast-Adresse, bei /31 beide, bei /32 eine.
    pub fn hosts(&self) -> impl Iterator<Item = Ipv4Addr> {
        let base = u64::from(u32::from(self.addr));
        let size = 1u64 << (32 - u32::from(self.prefix));
        let (first, last) = if self.prefix >= 31 { (base, base + size - 1) } else { (base + 1, base + size - 2) };
        (first..=last).map(|n| Ipv4Addr::from(n as u32))
    }
}

fn mask(prefix: u8) -> u32 {
    if prefix == 0 { 0 } else { u32::MAX << (32 - u32::from(prefix)) }
}

impl fmt::Display for Net4 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr, self.prefix)
    }
}

impl FromStr for Net4 {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (ip, prefix) = s.split_once('/').ok_or_else(|| format!("missing '/': {s}"))?;
        let ip: Ipv4Addr = ip.parse().map_err(|_| format!("invalid address: {s}"))?;
        let prefix: u8 = prefix.parse().map_err(|_| format!("invalid prefix: {s}"))?;
        Net4::containing(ip, prefix).ok_or_else(|| format!("invalid prefix: {s}"))
    }
}

impl From<Net4> for String {
    fn from(n: Net4) -> String {
        n.to_string()
    }
}

impl TryFrom<String> for Net4 {
    type Error = String;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containing_masks_host_bits() {
        let n = Net4::containing("192.168.178.20".parse().unwrap(), 24).unwrap();
        assert_eq!(n.to_string(), "192.168.178.0/24");
        assert!(n.contains("192.168.178.255".parse().unwrap()));
        assert!(!n.contains("192.168.179.1".parse().unwrap()));
    }

    #[test]
    fn hosts_skip_network_and_broadcast() {
        let n: Net4 = "10.0.0.0/30".parse().unwrap();
        let h: Vec<String> = n.hosts().map(|ip| ip.to_string()).collect();
        assert_eq!(h, ["10.0.0.1", "10.0.0.2"]);
        assert_eq!("10.0.0.0/24".parse::<Net4>().unwrap().hosts().count(), 254);
        assert_eq!("10.0.0.0/22".parse::<Net4>().unwrap().hosts().count(), 1022);
        assert_eq!("10.0.0.4/31".parse::<Net4>().unwrap().hosts().count(), 2);
        assert_eq!("10.0.0.4/32".parse::<Net4>().unwrap().hosts().count(), 1);
    }

    #[test]
    fn serde_roundtrip() {
        let n: Net4 = "172.16.5.0/24".parse().unwrap();
        let j = serde_json::to_string(&n).unwrap();
        assert_eq!(j, "\"172.16.5.0/24\"");
        assert_eq!(serde_json::from_str::<Net4>(&j).unwrap(), n);
        assert!("1.2.3.4/33".parse::<Net4>().is_err());
    }
}
