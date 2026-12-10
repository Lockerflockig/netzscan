//! „Erwarten“: Soll-Ist-Abgleich für neu eingerichtete Geräte mit fester IP.
//!
//! Typischer Fall: Ein Server wurde von jemand anderem vorkonfiguriert, die IP steht auf einem
//! Zettel. Man trägt Name + erwartete IP (optional die MAC vom Typenschild) ein, und netscan sagt
//! nach dem Scan, ob das stimmt:
//!
//! - **ok** – unter der IP antwortet ein (neues) Gerät, bei angegebener MAC genau dieses
//! - **elsewhere** – das Gerät ist unter einer anderen IP da (Zahlendreher auf dem Zettel?)
//! - **taken** – die IP gehört schon einem anderen, länger bekannten Gerät
//! - **conflict** – auf der IP antworten mehrere Geräte
//! - **missing** – nichts gefunden
//!
//! Die Einträge liegen im Speicher des Netzes ([`crate::store::NetworkStore::expected`]).

use std::collections::BTreeMap;
use std::net::Ipv4Addr;

use anyhow::{Result, bail};
use chrono::NaiveDateTime;
use common::Net4;
use common::netinfo::normalize_mac;
use serde::{Deserialize, Serialize};

use crate::conflict::Conflict;
use crate::sanitize::clean;
use crate::store::{NetworkStore, Record};

/// Höchstlänge eines Namens.
pub const MAX_NAME: usize = 64;
/// Ein Gerät, das so lange vor dem Eintrag schon bekannt war, gilt als „altes“ Gerät: steht es
/// unter der erwarteten IP, ist die IP vergeben (taken) und nicht der erwartete Server.
pub const KNOWN_BEFORE_HOURS: i64 = 24;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Expected {
    pub name: String,
    pub ip: Ipv4Addr,
    /// MAC vom Typenschild (optional), normalisiert.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Wann eingetragen (`2026-12-10 09:12`).
    pub created: String,
    /// Wann zuerst als „ok“ bestätigt; danach bleibt der Eintrag sichtbar, bis er entfernt wird.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Status {
    Ok { key: String },
    Elsewhere { key: String, ip: Ipv4Addr },
    Taken { key: String },
    Conflict,
    Missing,
}

impl Status {
    pub fn is_ok(&self) -> bool {
        matches!(self, Status::Ok { .. })
    }
}

/// Bewertet einen Eintrag gegen den gespeicherten Stand des Netzes.
///
/// `last_scan`: Zeit des letzten vollständigen Scans (online = dabei gesehen),
/// `own_key`: Schlüssel des eigenen Rechners, `gateway`: IP des Routers.
pub fn evaluate(
    e: &Expected,
    devices: &BTreeMap<String, Record>,
    last_scan: &str,
    conflicts: &[Conflict],
    own_key: Option<&str>,
    gateway: Option<Ipv4Addr>,
) -> Status {
    if conflicts.iter().any(|c| c.ip == e.ip) {
        return Status::Conflict;
    }
    let online = |r: &Record| !last_scan.is_empty() && r.last_seen.as_str() >= last_scan;
    let at_ip = devices.iter().find(|(_, r)| r.ip == Some(e.ip) && online(r)).map(|(k, r)| (k.clone(), r));

    if let Some(mac) = &e.mac {
        return match devices.get(mac).filter(|r| online(r)) {
            Some(r) if r.ip == Some(e.ip) => Status::Ok { key: mac.clone() },
            Some(r) if r.ip.is_some() => Status::Elsewhere { key: mac.clone(), ip: r.ip.expect("checked") },
            _ => match at_ip {
                Some((key, _)) => Status::Taken { key },
                None => Status::Missing,
            },
        };
    }

    if let Some((key, r)) = at_ip {
        let reserved = own_key == Some(key.as_str()) || gateway == Some(e.ip);
        return if reserved || known_before(&r.first_seen, &e.created) {
            Status::Taken { key }
        } else {
            Status::Ok { key }
        };
    }
    // Nichts unter der IP: gibt es genau ein neues Gerät woanders? Dann wohl ein Zahlendreher.
    let fresh: Vec<(&String, &Record)> = devices
        .iter()
        .filter(|(k, r)| {
            online(r) && r.ip.is_some() && own_key != Some(k.as_str()) && !known_before(&r.first_seen, &e.created)
        })
        .collect();
    match fresh.as_slice() {
        [(key, r)] => Status::Elsewhere { key: (*key).clone(), ip: r.ip.expect("filtered") },
        _ => Status::Missing,
    }
}

/// War ein Gerät (erste Sichtung `first_seen`) schon deutlich vor dem Eintrag (`created`) bekannt?
fn known_before(first_seen: &str, created: &str) -> bool {
    let parse = |s: &str| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").ok();
    match (parse(first_seen), parse(created)) {
        (Some(f), Some(c)) => c - f > chrono::Duration::hours(KNOWN_BEFORE_HOURS),
        // Unlesbare Zeit: lieber „bekannt“ annehmen, also nichts fälschlich bestätigen.
        _ => true,
    }
}

/// Neuer Eintrag. Name eindeutig (ohne Groß/Klein), IP im Netz des Speichers, MAC gültig.
pub fn add(st: &mut NetworkStore, name: &str, ip: Ipv4Addr, mac: Option<&str>, note: &str, now: &str) -> Result<()> {
    let name = clean(name.trim());
    if name.is_empty() {
        bail!("the name must not be empty");
    }
    if name.chars().count() > MAX_NAME {
        bail!("the name is longer than {MAX_NAME} characters");
    }
    if st.expected.iter().any(|e| e.name.eq_ignore_ascii_case(&name)) {
        bail!("'{name}' is already expected (remove it first with: netscan expect rm \"{name}\")");
    }
    if let Ok(net) = st.net.parse::<Net4>()
        && (!net.contains(ip) || !net.hosts().any(|h| h == ip))
    {
        bail!("{ip} is not a device address in this network ({net})");
    }
    let mac = match mac {
        Some(m) => Some(normalize_mac(m).ok_or_else(|| anyhow::anyhow!("'{m}' is not a MAC address"))?),
        None => None,
    };
    st.expected.push(Expected { name, ip, mac, note: clean(note.trim()), created: now.to_string(), done: None });
    Ok(())
}

/// Entfernt einen Eintrag (Name ohne Groß/Klein). `false`, wenn es ihn nicht gab.
pub fn remove(st: &mut NetworkStore, name: &str) -> bool {
    let before = st.expected.len();
    st.expected.retain(|e| !e.name.eq_ignore_ascii_case(name));
    st.expected.len() != before
}

/// Eintrag ist bestätigt: Zeit merken und – wenn das Gerät noch keinen eigenen Namen hat und
/// der Name frei ist – den Namen als Alias übernehmen.
pub fn apply_ok(st: &mut NetworkStore, name: &str, key: &str, now: &str) {
    let Some(e) = st.expected.iter_mut().find(|e| e.name.eq_ignore_ascii_case(name)) else { return };
    if e.done.is_none() {
        e.done = Some(now.to_string());
    }
    let alias = e.name.clone();
    let taken =
        st.devices.iter().any(|(k, r)| k != key && r.alias.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&alias)));
    if let Some(r) = st.devices.get_mut(key)
        && r.alias.is_none()
        && !taken
    {
        r.alias = Some(alias);
    }
}

/// Wertet alle (bzw. die genannten) Einträge aus und bestätigt die passenden ([`apply_ok`]).
pub fn check_all(
    st: &mut NetworkStore,
    names: &[String],
    conflicts: &[Conflict],
    own_key: Option<&str>,
    now: &str,
) -> Vec<(Expected, Status)> {
    let rows: Vec<(Expected, Status)> = st
        .expected
        .iter()
        .filter(|e| names.is_empty() || names.iter().any(|n| n.eq_ignore_ascii_case(&e.name)))
        .map(|e| (e.clone(), evaluate(e, &st.devices, &st.last_scan, conflicts, own_key, st.gateway)))
        .collect();
    for (e, status) in &rows {
        if let Status::Ok { key } = status {
            apply_ok(st, &e.name, key, now);
        }
    }
    rows
}

/// Konflikte aus dem gespeicherten Stand (Geräte mit `conflict`, die beim letzten Scan da waren).
pub fn stored_conflicts(st: &NetworkStore) -> Vec<Conflict> {
    let mut by_ip: BTreeMap<Ipv4Addr, Vec<String>> = BTreeMap::new();
    for (k, r) in &st.devices {
        if r.conflict
            && let Some(ip) = r.ip
            && !st.last_scan.is_empty()
            && r.last_seen >= st.last_scan
        {
            by_ip.entry(ip).or_default().push(k.clone());
        }
    }
    by_ip.into_iter().map(|(ip, macs)| Conflict { ip, macs }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCAN: &str = "2026-12-10 09:00";

    fn ip(last: u8) -> Ipv4Addr {
        Ipv4Addr::new(192, 168, 1, last)
    }

    fn rec(last: u8, first_seen: &str, last_seen: &str) -> Record {
        Record { ip: Some(ip(last)), first_seen: first_seen.into(), last_seen: last_seen.into(), ..Default::default() }
    }

    fn exp(last: u8, mac: Option<&str>) -> Expected {
        Expected {
            name: "HV-Server 3".into(),
            ip: ip(last),
            mac: mac.map(Into::into),
            note: String::new(),
            created: "2026-12-10 08:50".into(),
            done: None,
        }
    }

    fn eval(e: &Expected, devices: &[(&str, Record)]) -> Status {
        let map = devices.iter().map(|(k, r)| (k.to_string(), r.clone())).collect();
        evaluate(e, &map, SCAN, &[], Some("own"), Some(ip(1)))
    }

    #[test]
    fn ok_when_ip_matches_online_device() {
        let s = eval(&exp(47, None), &[("aa:00:00:00:00:01", rec(47, "2026-12-10 08:55", SCAN))]);
        assert_eq!(s, Status::Ok { key: "aa:00:00:00:00:01".into() });
    }

    #[test]
    fn ok_requires_mac_if_given() {
        let e = exp(47, Some("aa:00:00:00:00:02"));
        let s = eval(&e, &[("aa:00:00:00:00:01", rec(47, "2026-12-10 08:55", SCAN))]);
        assert_eq!(s, Status::Taken { key: "aa:00:00:00:00:01".into() });
        let s = eval(&e, &[("aa:00:00:00:00:02", rec(47, "2026-12-10 08:55", SCAN))]);
        assert!(s.is_ok());
    }

    #[test]
    fn elsewhere_when_mac_found_on_other_ip() {
        let e = exp(47, Some("aa:00:00:00:00:02"));
        let s = eval(&e, &[("aa:00:00:00:00:02", rec(74, "2026-12-01 08:00", SCAN))]);
        assert_eq!(s, Status::Elsewhere { key: "aa:00:00:00:00:02".into(), ip: ip(74) });
    }

    #[test]
    fn elsewhere_when_exactly_one_new_device_without_mac() {
        let new74 = ("aa:00:00:00:00:74", rec(74, "2026-12-10 08:58", SCAN));
        let old20 = ("aa:00:00:00:00:20", rec(20, "2026-11-01 08:00", SCAN));
        let s = eval(&exp(47, None), &[new74.clone(), old20]);
        assert_eq!(s, Status::Elsewhere { key: "aa:00:00:00:00:74".into(), ip: ip(74) });
        let new75 = ("aa:00:00:00:00:75", rec(75, "2026-12-10 08:59", SCAN));
        assert_eq!(eval(&exp(47, None), &[new74, new75]), Status::Missing, "zwei neue: nicht raten");
    }

    #[test]
    fn taken_when_device_older_than_entry() {
        let s = eval(&exp(47, None), &[("aa:00:00:00:00:01", rec(47, "2026-11-01 08:00", SCAN))]);
        assert_eq!(s, Status::Taken { key: "aa:00:00:00:00:01".into() });
        // Kurz vor dem Eintrag zum ersten Mal gesehen: das ist der erwartete Server.
        let s = eval(&exp(47, None), &[("aa:00:00:00:00:01", rec(47, "2026-12-10 07:00", SCAN))]);
        assert!(s.is_ok(), "{s:?}");
    }

    #[test]
    fn taken_for_own_ip_and_gateway() {
        let s = eval(&exp(30, None), &[("own", rec(30, "2026-12-10 08:55", SCAN))]);
        assert_eq!(s, Status::Taken { key: "own".into() });
        let s = eval(&exp(1, None), &[("gw", rec(1, "2026-12-10 08:55", SCAN))]);
        assert_eq!(s, Status::Taken { key: "gw".into() });
    }

    #[test]
    fn conflict_beats_ok() {
        let map: BTreeMap<String, Record> =
            [("aa:00:00:00:00:01".to_string(), rec(47, "2026-12-10 08:55", SCAN))].into_iter().collect();
        let c = [Conflict { ip: ip(47), macs: vec!["a".into(), "b".into()] }];
        assert_eq!(evaluate(&exp(47, None), &map, SCAN, &c, None, None), Status::Conflict);
    }

    #[test]
    fn missing_when_offline() {
        let s = eval(&exp(47, None), &[("aa:00:00:00:00:01", rec(47, "2026-12-10 08:55", "2026-12-09 10:00"))]);
        assert_eq!(s, Status::Missing);
        assert_eq!(eval(&exp(47, None), &[]), Status::Missing);
    }

    fn store() -> NetworkStore {
        NetworkStore { net: "192.168.1.0/24".into(), ..Default::default() }
    }

    #[test]
    fn add_rejects_duplicate_name_and_foreign_ip() {
        let mut st = store();
        add(&mut st, "HV-Server 3", ip(47), Some("AA-00-00-00-00-02"), "rack 2", SCAN).unwrap();
        assert_eq!(st.expected[0].mac.as_deref(), Some("aa:00:00:00:00:02"));
        assert!(add(&mut st, "hv-server 3", ip(48), None, "", SCAN).is_err(), "Name doppelt");
        assert!(add(&mut st, "Other", Ipv4Addr::new(10, 0, 0, 5), None, "", SCAN).is_err(), "fremdes Netz");
        assert!(add(&mut st, "Other", ip(0), None, "", SCAN).is_err(), "Netzadresse");
        assert!(add(&mut st, "Other", ip(48), Some("kaputt"), "", SCAN).is_err(), "MAC");
        assert!(add(&mut st, "  ", ip(48), None, "", SCAN).is_err(), "leer");
        assert!(add(&mut st, &"x".repeat(65), ip(48), None, "", SCAN).is_err(), "zu lang");
    }

    #[test]
    fn apply_ok_sets_alias_only_if_free() {
        let mut st = store();
        st.devices.insert("k1".into(), rec(47, SCAN, SCAN));
        st.devices.insert("k2".into(), Record { alias: Some("NAS".into()), ..rec(48, SCAN, SCAN) });
        st.devices.insert("k3".into(), rec(49, SCAN, SCAN));
        add(&mut st, "HV-Server 3", ip(47), None, "", SCAN).unwrap();
        add(&mut st, "Other", ip(48), None, "", SCAN).unwrap();
        add(&mut st, "nas", ip(49), None, "", SCAN).unwrap();
        apply_ok(&mut st, "HV-Server 3", "k1", "2026-12-10 09:05");
        apply_ok(&mut st, "Other", "k2", "2026-12-10 09:05");
        apply_ok(&mut st, "nas", "k3", "2026-12-10 09:05");
        assert_eq!(st.devices["k1"].alias.as_deref(), Some("HV-Server 3"));
        assert_eq!(st.devices["k2"].alias.as_deref(), Some("NAS"), "eigener Name bleibt");
        assert_eq!(st.devices["k3"].alias, None, "Name schon an anderes Gerät vergeben");
        assert!(st.expected.iter().all(|e| e.done.as_deref() == Some("2026-12-10 09:05")));
        apply_ok(&mut st, "HV-Server 3", "k1", "2026-12-10 10:00");
        assert_eq!(st.expected[0].done.as_deref(), Some("2026-12-10 09:05"), "erste Bestätigung bleibt");
    }

    #[test]
    fn stored_conflicts_only_from_last_scan() {
        let mut st = store();
        st.last_scan = SCAN.into();
        st.devices.insert("a".into(), Record { conflict: true, ..rec(5, SCAN, SCAN) });
        st.devices.insert("b".into(), Record { conflict: true, ..rec(5, SCAN, SCAN) });
        st.devices.insert("c".into(), Record { conflict: true, ..rec(6, SCAN, "2026-12-01 10:00") });
        let c = stored_conflicts(&st);
        assert_eq!(c, vec![Conflict { ip: ip(5), macs: vec!["a".into(), "b".into()] }]);
    }
}
