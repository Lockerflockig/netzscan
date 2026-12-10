//! Was die Oberfläche zu sehen bekommt: einfache, serialisierbare Strukturen und die reine
//! Logik dazu (ohne Tauri, damit sie sich ohne Fenster testen lässt).
//!
//! Alle Texte aus dem Netz (Namen, Hersteller) laufen durch `sanitize::clean`. Die Oberfläche
//! zeigt sie zusätzlich nur als Text an, nie als HTML.

use std::collections::BTreeMap;
use std::net::{Ipv4Addr, Ipv6Addr};

use netscan::device::Device;
use netscan::expect::{Expected, Status};
use netscan::history::{self, Snapshot};
use netscan::sanitize::clean;
use netscan::store::{NetworkStore, Record};
use netscan::table::short_vendor;
use netscan::vendor::is_random_mac;
use serde::{Deserialize, Serialize};

/// Ein Gerät in Tabelle, Kacheln, Verlauf und Vergleich.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceRow {
    /// Woran das Gerät wiedererkannt wird: MAC, ohne MAC die IP.
    pub key: String,
    pub ip: Option<Ipv4Addr>,
    pub mac: Option<String>,
    pub ip6: Vec<Ipv6Addr>,
    pub vendor: String,
    /// Kurzform wie in der Tabelle von netscan („AVM“ statt „AVM Audiovisuelles …“).
    pub vendor_short: String,
    pub name: String,
    pub alias: String,
    pub first_seen: String,
    pub last_seen: String,
    pub online: bool,
    pub ignored: bool,
    pub own: bool,
    pub gateway: bool,
    pub is_new: bool,
    pub random_mac: bool,
    pub rtt_ms: Option<f32>,
    pub open_ports: Vec<u16>,
    pub ports_checked: String,
    /// Ein anderes Gerät hat (beim letzten Scan) dieselbe IP.
    pub conflict: bool,
}

/// Was für die Zeilen eines gespeicherten Netzes zusätzlich gebraucht wird.
#[derive(Debug, Default)]
pub struct RowContext {
    /// MAC des eigenen Rechners, falls das Netz das aktuelle ist.
    pub own_mac: Option<String>,
    /// Antwortzeiten aus dem letzten Scan dieser Sitzung.
    pub rtt: BTreeMap<String, f32>,
}

/// Gilt ein Gerät als online? Es wurde beim letzten vollständigen Scan gesehen.
/// (Teil-Scans setzen `last_scan` nicht – neu gefundene Geräte sind dann „jünger“.)
pub fn is_online(st: &NetworkStore, r: &Record) -> bool {
    !st.last_scan.is_empty() && r.last_seen >= st.last_scan
}

/// Neu = erst beim letzten Scan dazugekommen, aber nicht beim allerersten Scan des Netzes.
fn is_new(st: &NetworkStore, r: &Record) -> bool {
    let first_scan_of_net = st.devices.values().all(|o| o.first_seen == r.first_seen);
    !st.last_scan.is_empty() && r.first_seen >= st.last_scan && !first_scan_of_net
}

/// Alle bekannten Geräte eines Netzes, sortiert nach IP.
pub fn rows_from_store(st: &NetworkStore, ctx: &RowContext) -> Vec<DeviceRow> {
    let mut rows: Vec<DeviceRow> = st
        .devices
        .iter()
        .map(|(key, r)| {
            let mac = common::netinfo::normalize_mac(key);
            DeviceRow {
                key: key.clone(),
                ip: r.ip,
                ip6: r.ip6.clone(),
                vendor: clean(&r.vendor),
                vendor_short: short_vendor(&clean(&r.vendor)),
                name: clean(&r.name),
                alias: clean(r.alias.as_deref().unwrap_or_default()),
                first_seen: r.first_seen.clone(),
                last_seen: r.last_seen.clone(),
                online: is_online(st, r),
                ignored: r.ignored,
                own: mac.is_some() && mac == ctx.own_mac,
                gateway: r.ip.is_some() && r.ip == st.gateway,
                is_new: is_new(st, r),
                random_mac: mac.as_deref().is_some_and(is_random_mac),
                rtt_ms: ctx.rtt.get(key).copied(),
                open_ports: r.open_ports.clone(),
                ports_checked: r.ports_checked.clone(),
                conflict: r.conflict && is_online(st, r),
                mac,
            }
        })
        .collect();
    rows.sort_by_key(|d| (d.ip.is_none(), d.ip, d.key.clone()));
    rows
}

/// Gerät aus einem gespeicherten Scan.
pub fn row_from_device(d: &Device) -> DeviceRow {
    DeviceRow {
        key: d.ident(),
        ip: d.ip,
        mac: d.mac.clone(),
        ip6: d.ip6.clone(),
        vendor: clean(&d.vendor),
        vendor_short: short_vendor(&clean(&d.vendor)),
        name: clean(&d.name),
        alias: clean(&d.alias),
        first_seen: d.first_seen.clone(),
        last_seen: String::new(),
        online: !d.offline,
        ignored: d.ignored,
        own: d.own,
        gateway: d.gateway,
        is_new: d.new,
        random_mac: d.mac.as_deref().is_some_and(is_random_mac),
        rtt_ms: d.rtt_ms,
        open_ports: Vec::new(),
        ports_checked: String::new(),
        conflict: d.conflict,
    }
}

/// Umgekehrt: eine Zeile als `Device`, damit der Filter von netscan sie prüfen kann.
pub fn device_from_row(r: &DeviceRow) -> Device {
    Device {
        ip: r.ip,
        mac: r.mac.clone(),
        ip6: r.ip6.clone(),
        vendor: r.vendor.clone(),
        name: r.name.clone(),
        alias: r.alias.clone(),
        rtt_ms: r.rtt_ms,
        first_seen: r.first_seen.clone(),
        own: r.own,
        gateway: r.gateway,
        new: r.is_new,
        ignored: r.ignored,
        offline: !r.online,
        conflict: r.conflict,
    }
}

/// Ein erwartetes Gerät mit Ergebnis des Abgleichs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpectedRow {
    pub name: String,
    pub ip: Ipv4Addr,
    pub mac: Option<String>,
    pub note: String,
    pub created: String,
    pub done: Option<String>,
    /// ok | elsewhere | taken | conflict | missing
    pub status: String,
    /// Das gefundene Gerät (ok, elsewhere, taken).
    pub match_key: Option<String>,
    /// Bei „elsewhere“: wo es tatsächlich ist.
    pub match_ip: Option<Ipv4Addr>,
    /// Anzeigename des gefundenen Geräts (eigener Name, sonst gefundener Name, sonst Hersteller).
    pub match_label: String,
}

pub fn expected_rows(st: &NetworkStore, rows: &[(Expected, Status)]) -> Vec<ExpectedRow> {
    rows.iter()
        .map(|(e, s)| {
            let (status, key, ip) = match s {
                Status::Ok { key } => ("ok", Some(key.clone()), None),
                Status::Elsewhere { key, ip } => ("elsewhere", Some(key.clone()), Some(*ip)),
                Status::Taken { key } => ("taken", Some(key.clone()), None),
                Status::Conflict => ("conflict", None, None),
                Status::Missing => ("missing", None, None),
            };
            let label = key
                .as_ref()
                .and_then(|k| st.devices.get(k))
                .map(|r| {
                    let alias = r.alias.clone().unwrap_or_default();
                    let pick = [alias, r.name.clone(), short_vendor(&r.vendor)];
                    clean(pick.into_iter().find(|x| !x.is_empty()).as_deref().unwrap_or_default())
                })
                .unwrap_or_default();
            ExpectedRow {
                name: clean(&e.name),
                ip: e.ip,
                mac: e.mac.clone(),
                note: clean(&e.note),
                created: e.created.clone(),
                done: e.done.clone(),
                status: status.into(),
                match_key: key,
                match_ip: ip,
                match_label: label,
            }
        })
        .collect()
}

/// Ein gespeichertes Netz in der Übersicht.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkSummary {
    pub id: String,
    /// Anzeigename: eigener Name oder Subnetz.
    pub label: String,
    /// Eigener Name, falls vergeben.
    pub custom_label: Option<String>,
    pub net: String,
    pub gateway: Option<Ipv4Addr>,
    pub gateway_mac: Option<String>,
    pub last_scan: String,
    pub devices: usize,
    pub online: usize,
    pub ignored: usize,
    pub skip: bool,
    pub scans: usize,
    pub current: bool,
}

pub fn summary(st: &NetworkStore, scans: usize, current: bool) -> NetworkSummary {
    NetworkSummary {
        id: st.id.clone(),
        label: clean(&st.display_name()),
        custom_label: st.label.as_deref().map(clean),
        net: st.net.clone(),
        gateway: st.gateway,
        gateway_mac: st.gateway_mac.clone(),
        last_scan: st.last_scan.clone(),
        devices: st.devices.len(),
        online: st.devices.values().filter(|r| is_online(st, r)).count(),
        ignored: st.ignored_count(),
        skip: st.skip,
        scans,
        current,
    }
}

/// Ein Eintrag der Verlaufsliste, mit Änderungen gegenüber dem Scan davor.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    /// 0 = neuester Scan.
    pub index: usize,
    pub time: String,
    pub devices: usize,
    pub note: String,
    pub skipped: usize,
    /// Änderungen gegenüber dem nächstälteren Scan (`None` beim ältesten).
    pub changes: Option<Changes>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    pub added: usize,
    pub gone: usize,
    pub moved: usize,
}

/// `snaps`: neuester zuerst (wie `history::list`).
pub fn history_entries(snaps: &[Snapshot]) -> Vec<HistoryEntry> {
    snaps
        .iter()
        .enumerate()
        .map(|(i, s)| HistoryEntry {
            index: i,
            time: s.time.clone(),
            devices: s.devices.len(),
            note: clean(&s.note),
            skipped: s.skipped,
            changes: snaps.get(i + 1).map(|older| {
                let d = history::compare(&older.devices, &s.devices);
                Changes { added: d.added.len(), gone: d.gone.len(), moved: d.moved.len() }
            }),
        })
        .collect()
}

/// Kopfdaten eines gespeicherten Scans.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotInfo {
    pub index: usize,
    pub time: String,
    pub label: String,
    pub net: String,
    pub dev: String,
    pub own_ip: Option<Ipv4Addr>,
    pub gateway: Option<Ipv4Addr>,
    pub note: String,
    pub devices: Vec<DeviceRow>,
}

pub fn snapshot_info(index: usize, s: &Snapshot) -> SnapshotInfo {
    SnapshotInfo {
        index,
        time: s.time.clone(),
        label: clean(&s.label),
        net: s.net.clone(),
        dev: clean(&s.dev),
        own_ip: s.own_ip,
        gateway: s.gateway,
        note: clean(&s.note),
        devices: s.devices.iter().map(row_from_device).collect(),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovedRow {
    pub before: DeviceRow,
    pub after: DeviceRow,
}

/// Vergleich zweier Scans: wie `history::compare`, dazu die unveränderten Geräte.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub before: String,
    pub after: String,
    pub added: Vec<DeviceRow>,
    pub gone: Vec<DeviceRow>,
    pub moved: Vec<MovedRow>,
    pub unchanged: Vec<DeviceRow>,
}

pub fn comparison(older: &Snapshot, newer: &Snapshot) -> Comparison {
    let d = history::compare(&older.devices, &newer.devices);
    let changed: std::collections::HashSet<String> =
        d.added.iter().map(Device::ident).chain(d.moved.iter().map(|m| m.after.ident())).collect();
    let mut unchanged: Vec<&Device> = newer
        .devices
        .iter()
        .filter(|n| !changed.contains(&n.ident()) && older.devices.iter().any(|o| o.ident() == n.ident()))
        .collect();
    unchanged.sort_by_key(|d| d.sort_key());
    Comparison {
        before: older.time.clone(),
        after: newer.time.clone(),
        added: d.added.iter().map(row_from_device).collect(),
        gone: d.gone.iter().map(row_from_device).collect(),
        moved: d
            .moved
            .iter()
            .map(|m| MovedRow { before: row_from_device(&m.before), after: row_from_device(&m.after) })
            .collect(),
        unchanged: unchanged.into_iter().map(row_from_device).collect(),
    }
}

/// Scan-Optionen aus der Oberfläche.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScanRequest {
    /// Ignore-Liste diesmal nicht beachten.
    pub include_ignored: bool,
    /// Namen nicht auflösen (schneller).
    pub skip_names: bool,
    /// Nur nach neuen Geräten suchen.
    pub skip_known: bool,
    /// Bereich, z. B. `192.168.178.10` bis `192.168.178.50` (beide leer = ganzes Netz).
    pub range_from: String,
    pub range_to: String,
    /// Nicht im Verlauf speichern.
    pub no_history: bool,
}

impl ScanRequest {
    pub fn options(&self) -> Result<netscan::scan::Options, String> {
        let (from, to) = (self.range_from.trim(), self.range_to.trim());
        let range = match (from.is_empty(), to.is_empty()) {
            (true, true) => None,
            (false, false) => {
                let parse =
                    |s: &str| s.parse::<Ipv4Addr>().map_err(|_| format!("'{}' is not an IPv4 address", clean(s)));
                let (a, b) = (parse(from)?, parse(to)?);
                if u32::from(a) > u32::from(b) {
                    return Err(format!("the range starts after it ends: {a} – {b}"));
                }
                Some((a, b))
            }
            _ => return Err("give both ends of the range, or neither".into()),
        };
        Ok(netscan::scan::Options {
            all: self.include_ignored,
            names: !self.skip_names,
            update_store: true,
            history: !self.no_history,
            range,
            skip_known: self.skip_known,
        })
    }
}

/// Fortschritt eines Scans, live an die Oberfläche.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ScanEvent {
    Net { net: String, dev: String, ip: Ipv4Addr },
    Host { ip: Ipv4Addr, mac: String, vendor: String },
    Names { count: usize },
}

/// Ergebnis eines Scans.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub network_id: String,
    pub label: String,
    pub found: usize,
    pub new: usize,
    pub offline: usize,
    pub duration_ms: u64,
    pub partial: bool,
    pub complete: bool,
    pub first_scan: bool,
    pub note: String,
    pub migrated: Option<String>,
    pub conflicts: Vec<netscan::conflict::Conflict>,
    /// Erwartete Geräte, die mit diesem Scan bestätigt wurden (für Benachrichtigungen).
    pub expected_ok: Vec<String>,
}

/// Fortschritt einer Port-Prüfung.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PortEvent {
    Open { port: u16, service: String },
    Checked { done: usize, total: usize },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenPort {
    pub port: u16,
    pub service: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortResult {
    pub ip: Ipv4Addr,
    pub checked: usize,
    pub open: Vec<OpenPort>,
    pub cancelled: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(first: &str, last: &str, ip: u8) -> Record {
        Record {
            first_seen: first.into(),
            last_seen: last.into(),
            ip: Some(Ipv4Addr::new(10, 0, 0, ip)),
            ..Default::default()
        }
    }

    fn store() -> NetworkStore {
        let mut st = NetworkStore {
            id: "gw-x".into(),
            net: "10.0.0.0/24".into(),
            gateway: Some(Ipv4Addr::new(10, 0, 0, 1)),
            last_scan: "2026-12-10 09:00".into(),
            ..Default::default()
        };
        st.devices.insert("aa:aa:aa:aa:aa:01".into(), rec("2026-12-01 10:00", "2026-12-10 09:00", 1));
        st.devices.insert("aa:aa:aa:aa:aa:20".into(), rec("2026-12-10 09:00", "2026-12-10 09:00", 20));
        st.devices.insert("aa:aa:aa:aa:aa:30".into(), rec("2026-12-01 10:00", "2026-12-05 10:00", 30));
        st.devices.insert("da:00:00:00:00:40".into(), rec("2026-12-01 10:00", "2026-12-10 09:00", 40));
        st
    }

    #[test]
    fn rows_know_online_new_gateway_and_own() {
        let st = store();
        let ctx = RowContext { own_mac: Some("da:00:00:00:00:40".into()), ..Default::default() };
        let rows = rows_from_store(&st, &ctx);
        let by_ip = |n: u8| rows.iter().find(|r| r.ip == Some(Ipv4Addr::new(10, 0, 0, n))).unwrap();
        assert!(by_ip(1).gateway && by_ip(1).online && !by_ip(1).is_new);
        assert!(by_ip(20).is_new && by_ip(20).online);
        assert!(!by_ip(30).online, "beim letzten Scan nicht gesehen");
        assert!(by_ip(40).own && by_ip(40).random_mac);
        assert_eq!(rows.iter().map(|r| r.ip.unwrap().octets()[3]).collect::<Vec<_>>(), [1, 20, 30, 40]);
        let s = summary(&st, 2, true);
        assert_eq!((s.devices, s.online, s.scans), (4, 3, 2));
    }

    #[test]
    fn first_scan_marks_nothing_as_new() {
        let mut st = store();
        for r in st.devices.values_mut() {
            r.first_seen = st.last_scan.clone();
        }
        assert!(rows_from_store(&st, &RowContext::default()).iter().all(|r| !r.is_new));
    }

    #[test]
    fn names_are_cleaned() {
        let mut st = store();
        st.devices.get_mut("aa:aa:aa:aa:aa:01").unwrap().name = "evil\u{202e}gnp.exe".into();
        let rows = rows_from_store(&st, &RowContext::default());
        assert!(!rows[0].name.contains('\u{202e}'));
    }

    #[test]
    fn rows_round_trip_into_filterable_devices() {
        let rows = rows_from_store(&store(), &RowContext::default());
        let f = netscan::filter::Filter::parse(&["is:offline"]).unwrap();
        let hits: Vec<_> = rows.iter().filter(|r| f.matches(&device_from_row(r))).collect();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].ip, Some(Ipv4Addr::new(10, 0, 0, 30)));
    }

    fn snap(time: &str, devs: &[(u8, &str)]) -> Snapshot {
        Snapshot {
            time: time.into(),
            devices: devs
                .iter()
                .map(|(ip, mac)| Device {
                    ip: Some(Ipv4Addr::new(10, 0, 0, *ip)),
                    mac: Some((*mac).into()),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn history_counts_changes_against_the_older_scan() {
        let newer = snap("b", &[(1, "aa"), (5, "bb"), (9, "dd")]);
        let older = snap("a", &[(1, "aa"), (4, "bb"), (7, "cc")]);
        let e = history_entries(&[newer.clone(), older.clone()]);
        assert_eq!(e[0].changes, Some(Changes { added: 1, gone: 1, moved: 1 }));
        assert_eq!(e[1].changes, None);
        let c = comparison(&older, &newer);
        assert_eq!(c.unchanged.len(), 1);
        assert_eq!(c.unchanged[0].key, "aa");
        assert_eq!((c.added.len(), c.gone.len(), c.moved.len()), (1, 1, 1));
    }

    #[test]
    fn scan_requests_become_options() {
        let o = ScanRequest::default().options().unwrap();
        assert!(o.names && o.history && !o.partial());
        let r = ScanRequest { range_from: "10.0.0.5".into(), range_to: "10.0.0.9".into(), ..Default::default() };
        assert_eq!(r.options().unwrap().range, Some((Ipv4Addr::new(10, 0, 0, 5), Ipv4Addr::new(10, 0, 0, 9))));
        let half = ScanRequest { range_from: "10.0.0.5".into(), ..Default::default() };
        assert!(half.options().is_err());
        let back = ScanRequest { range_from: "10.0.0.9".into(), range_to: "10.0.0.5".into(), ..Default::default() };
        assert!(back.options().is_err());
    }

    #[test]
    fn events_are_tagged_for_typescript() {
        let e = ScanEvent::Host { ip: Ipv4Addr::new(10, 0, 0, 2), mac: "aa".into(), vendor: "X".into() };
        assert_eq!(serde_json::to_string(&e).unwrap(), r#"{"kind":"host","ip":"10.0.0.2","mac":"aa","vendor":"X"}"#);
        let p = PortEvent::Checked { done: 1, total: 2 };
        assert_eq!(serde_json::to_string(&p).unwrap(), r#"{"kind":"checked","done":1,"total":2}"#);
    }

    #[test]
    fn device_row_has_conflict() {
        let mut st = NetworkStore { last_scan: "2026-12-10 09:00".into(), ..Default::default() };
        st.devices.insert(
            "aa:bb:cc:dd:ee:01".into(),
            Record { conflict: true, ..rec("2026-12-01 10:00", "2026-12-10 09:00", 5) },
        );
        let rows = rows_from_store(&st, &RowContext::default());
        assert!(rows[0].conflict);
        let d = netscan::device::Device { conflict: true, ..Default::default() };
        assert!(row_from_device(&d).conflict);
    }

    #[test]
    fn expected_rows_carry_status() {
        use netscan::expect::{Expected, Status};
        let mut st = NetworkStore::default();
        st.devices.insert("k1".into(), Record { alias: Some("NAS".into()), ..rec("a", "b", 74) });
        let e = Expected {
            name: "HV-Server 3".into(),
            ip: Ipv4Addr::new(10, 0, 0, 47),
            mac: None,
            note: "Rack 2".into(),
            created: "2026-12-10 08:00".into(),
            done: None,
        };
        let rows = expected_rows(
            &st,
            &[
                (e.clone(), Status::Elsewhere { key: "k1".into(), ip: Ipv4Addr::new(10, 0, 0, 74) }),
                (e, Status::Missing),
            ],
        );
        assert_eq!(rows[0].status, "elsewhere");
        assert_eq!(rows[0].match_key.as_deref(), Some("k1"));
        assert_eq!(rows[0].match_ip, Some(Ipv4Addr::new(10, 0, 0, 74)));
        assert_eq!(rows[0].match_label, "NAS");
        assert_eq!(rows[1].status, "missing");
        assert_eq!(rows[1].match_key, None);
        assert_eq!(serde_json::to_value(&rows[0]).unwrap()["matchIp"], "10.0.0.74");
    }
}
