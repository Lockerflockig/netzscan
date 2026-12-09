//! Ein kompletter Scan: Probe starten, Geräte zusammenbauen, Namen auflösen,
//! Speicher und Verlauf aktualisieren.

use std::collections::{BTreeMap, HashSet};
use std::net::Ipv4Addr;
use std::ops::ControlFlow;
use std::time::{Duration, Instant};

use anyhow::Result;
use common::netinfo::normalize_mac;
use common::protocol::{Host4, ProbeEvent};

use crate::device::Device;
use crate::history::{self, Snapshot};
use crate::probe::{self, ProbeResult};
use crate::store::{self, Record};
use crate::vendor::Vendors;
use crate::{migrate, names};

#[derive(Debug, Clone)]
pub struct Options {
    /// Ignore-Liste diesmal nicht beachten (alles scannen).
    pub all: bool,
    /// Namen per DNS/mDNS/NetBIOS auflösen.
    pub names: bool,
    /// Bekannte Geräte und „zuletzt gesehen“ im Speicher aktualisieren.
    pub update_store: bool,
    /// Den Scan im Verlauf ablegen (nur vollständige Scans werden gespeichert).
    pub history: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { all: false, names: true, update_store: true, history: true }
    }
}

/// Fortschritt für Anzeige und Abbruch.
pub enum Progress<'a> {
    Probe(&'a ProbeEvent),
    /// Probe fertig, jetzt werden Namen für so viele Geräte aufgelöst.
    Names(usize),
}

pub struct Outcome {
    pub snapshot: Snapshot,
    /// Erster Scan in diesem Netz (dann wird nichts als „NEU“ markiert).
    pub first_scan: bool,
    /// Bekannte Geräte, die diesmal nicht geantwortet haben.
    pub offline: Vec<Device>,
    /// `false`, wenn der Scan vorzeitig beendet wurde.
    pub complete: bool,
    pub duration: Duration,
    /// Meldung der Übernahme alter Python-Daten (nur beim ersten Mal).
    pub migrated: Option<String>,
}

/// Scannt das aktuelle Netz. `progress` kann mit `ControlFlow::Break` den Probe vorzeitig beenden.
pub fn run(opts: &Options, mut progress: impl FnMut(Progress) -> ControlFlow<()>) -> Result<Outcome> {
    let started = Instant::now();
    // Ignorierte Adressen vorab ermitteln, falls der Skip-Modus an ist.
    let mut exclude: Vec<Ipv4Addr> = Vec::new();
    if !opts.all
        && let Ok((id, _)) = store::current_id()
        && store::exists(&id)
    {
        let s = store::open(&id)?;
        if s.data.skip {
            exclude = s.data.devices.values().filter(|r| r.ignored).filter_map(|r| r.ip).collect();
        }
    }
    let res = probe::run(&exclude, |ev| progress(Progress::Probe(ev)))?;
    let wanted: Vec<Ipv4Addr> = if opts.names { res.hosts.iter().map(|h| h.ip).collect() } else { Vec::new() };
    if !wanted.is_empty() {
        let _ = progress(Progress::Names(wanted.len()));
    }
    let names = names::resolve(&wanted, res.info.ip, names::TIMEOUT);
    finish(res, &names, opts, started)
}

/// Geräteliste aus dem Probe-Ergebnis (ohne Speicher): IPv4-Geräte, eigener Rechner, IPv6 per MAC zugeordnet.
pub fn devices_from(res: &ProbeResult, vendors: &Vendors) -> Vec<Device> {
    let vendor = |mac: &str| vendors.lookup(mac).unwrap_or_default().to_string();
    let mut devices: Vec<Device> = res
        .hosts
        .iter()
        .map(|h| Device {
            ip: Some(h.ip),
            mac: Some(h.mac.clone()),
            vendor: vendor(&h.mac),
            rtt_ms: h.rtt_ms,
            gateway: Some(h.ip) == res.info.gateway,
            ..Default::default()
        })
        .collect();
    devices.push(Device {
        ip: Some(res.info.ip),
        mac: res.info.mac.clone(),
        ip6: res.info.ip6.clone(),
        vendor: res.info.mac.as_deref().map(vendor).unwrap_or_default(),
        name: hostname(),
        own: true,
        ..Default::default()
    });
    for h in &res.hosts6 {
        let Some(mac) = normalize_mac(&h.mac) else { continue };
        match devices.iter_mut().find(|d| d.mac.as_deref() == Some(mac.as_str())) {
            Some(d) => {
                if !d.ip6.contains(&h.ip6) {
                    d.ip6.push(h.ip6);
                }
            }
            None => devices.push(Device {
                mac: Some(mac.clone()),
                ip6: vec![h.ip6],
                vendor: vendor(&mac),
                ..Default::default()
            }),
        }
    }
    for d in &mut devices {
        d.ip6.sort();
    }
    devices
}

fn finish(
    res: ProbeResult,
    names: &std::collections::HashMap<Ipv4Addr, String>,
    opts: &Options,
    started: Instant,
) -> Result<Outcome> {
    let vendors = Vendors::load_system();
    let id = store::network_id(res.gateway_mac.as_deref(), &res.info.net);
    let mut st = store::open(&id)?;
    let migration =
        if opts.update_store && st.data.devices.is_empty() { migrate::auto(&mut st.data, &res.info.net) } else { None };
    let first_scan = st.data.devices.is_empty();
    let now = chrono::Local::now();
    let stamp = now.format("%Y-%m-%d %H:%M").to_string();

    let mut devices = devices_from(&res, &vendors);
    let mut seen = HashSet::new();
    for d in &mut devices {
        if let Some(n) = d.ip.and_then(|ip| names.get(&ip)) {
            d.name = n.clone();
        }
        let key = d.ident();
        seen.insert(key.clone());
        let known = st.data.devices.contains_key(&key);
        let fresh = Record { first_seen: stamp.clone(), ..Default::default() };
        let mut scratch;
        let rec = if opts.update_store {
            st.data.devices.entry(key).or_insert(fresh)
        } else {
            // Nur lesen: mit einer Kopie arbeiten, damit nichts gespeichert wird.
            scratch = st.data.devices.get(&key).cloned().unwrap_or(fresh);
            &mut scratch
        };
        rec.last_seen = stamp.clone();
        if d.ip.is_some() {
            rec.ip = d.ip;
        }
        if !d.ip6.is_empty() {
            rec.ip6 = d.ip6.clone();
        }
        if !d.vendor.is_empty() {
            rec.vendor = d.vendor.clone();
        }
        if d.name.is_empty() {
            d.name = rec.name.clone(); // zuletzt bekannter Name
        } else {
            rec.name = d.name.clone();
        }
        d.alias = rec.alias.clone().unwrap_or_default();
        d.new = !known && !first_scan;
        d.ignored = rec.ignored;
        d.first_seen = rec.first_seen.clone();
    }
    devices.sort_by_key(Device::sort_key);
    let offline = offline_devices(&st.data.devices, &seen);

    st.data.net = res.info.net.to_string();
    st.data.gateway = res.info.gateway;
    if res.gateway_mac.is_some() {
        st.data.gateway_mac = res.gateway_mac.clone();
    }
    if opts.update_store {
        st.data.last_scan = stamp;
        st.save()?;
        // Alte Python-Dateien erst als übernommen markieren, wenn der neue Speicher sicher steht.
        if let Some(set) = migration.as_ref().and_then(|m| m.imported.as_ref()) {
            migrate::mark_done(set);
        }
    }
    let migrated = migration.map(|m| m.message);

    let snapshot = Snapshot {
        time: now.format("%Y-%m-%d %H:%M:%S").to_string(),
        network_id: id,
        label: st.data.display_name(),
        net: res.info.net.to_string(),
        dev: res.info.dev,
        own_ip: Some(res.info.ip),
        gateway: res.info.gateway,
        note: res.info.note,
        skipped: res.skipped,
        devices,
    };
    drop(st);
    if opts.history && res.complete {
        history::save(&snapshot)?;
    }
    Ok(Outcome { snapshot, first_scan, offline, complete: res.complete, duration: started.elapsed(), migrated })
}

/// Gespeicherte Geräte des aktuellen Netzes (ohne Sperre zu halten, ohne etwas anzulegen)
/// und ob es der erste Scan dieses Netzes wäre.
pub fn known_devices() -> (BTreeMap<String, Record>, bool) {
    match store::current_id() {
        Ok((id, _)) if store::exists(&id) => match store::open(&id) {
            Ok(s) => {
                let first = s.data.devices.is_empty();
                (s.data.devices.clone(), first)
            }
            Err(_) => (BTreeMap::new(), true),
        },
        _ => (BTreeMap::new(), true),
    }
}

/// Vorläufiges Gerät aus einem einzelnen ARP-Treffer, solange der Scan noch läuft
/// (Live-Anzeige, früher Abbruch bei `find --first`). `gateway` kommt aus dem `net`-Ereignis.
///
/// Es fehlen noch Namen und IPv6-Adressen – siehe [`crate::filter::Filter::allows_early_stop`].
pub fn preview(
    h: &Host4,
    vendors: &Vendors,
    known: &BTreeMap<String, Record>,
    first_scan: bool,
    gateway: Option<Ipv4Addr>,
) -> Device {
    let rec = known.get(&h.mac);
    Device {
        ip: Some(h.ip),
        mac: Some(h.mac.clone()),
        gateway: Some(h.ip) == gateway,
        vendor: vendors.lookup(&h.mac).unwrap_or_default().to_string(),
        name: rec.map(|r| r.name.clone()).unwrap_or_default(),
        alias: rec.and_then(|r| r.alias.clone()).unwrap_or_default(),
        ignored: rec.is_some_and(|r| r.ignored),
        new: rec.is_none() && !first_scan,
        first_seen: rec.map(|r| r.first_seen.clone()).unwrap_or_default(),
        rtt_ms: h.rtt_ms,
        ..Default::default()
    }
}

/// Bekannte Geräte, die nicht in `seen` sind, als Geräte mit `offline = true`.
pub fn offline_devices(records: &BTreeMap<String, Record>, seen: &HashSet<String>) -> Vec<Device> {
    let mut out: Vec<Device> = records
        .iter()
        .filter(|(k, _)| !seen.contains(*k))
        .map(|(k, r)| Device {
            ip: r.ip,
            mac: normalize_mac(k),
            ip6: r.ip6.clone(),
            vendor: r.vendor.clone(),
            name: r.name.clone(),
            alias: r.alias.clone().unwrap_or_default(),
            first_seen: r.first_seen.clone(),
            ignored: r.ignored,
            offline: true,
            ..Default::default()
        })
        .collect();
    out.sort_by_key(Device::sort_key);
    out
}

pub fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname").map(|s| s.trim().to_string()).unwrap_or_default()
}
