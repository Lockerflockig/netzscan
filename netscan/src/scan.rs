//! Ein kompletter Scan: Probe starten, Geräte zusammenbauen, Speicher und Verlauf aktualisieren.

use std::net::Ipv4Addr;

use anyhow::Result;

use crate::device::Device;
use crate::history::{self, Snapshot};
use crate::store;
use crate::vendor::Vendors;
use crate::{probe, ui};

pub struct Outcome {
    pub snapshot: Snapshot,
    /// Erster Scan in diesem Netz (dann wird nichts als „NEU“ markiert).
    pub first_scan: bool,
}

/// Scannt das aktuelle Netz. `all = true`: Ignore-Liste diesmal nicht beachten.
pub fn run(all: bool) -> Result<Outcome> {
    // Ignorierte Adressen vorab ermitteln, falls der Skip-Modus an ist.
    let mut exclude: Vec<Ipv4Addr> = Vec::new();
    if !all
        && let Ok((id, _)) = store::current_id()
        && store::exists(&id)
    {
        let s = store::open(&id)?;
        if s.data.skip {
            exclude = s.data.devices.values().filter(|r| r.ignored).filter_map(|r| r.ip).collect();
        }
    }

    ui::status("Scanning …");
    let mut found = 0usize;
    let res = probe::run(&exclude, |ev| {
        if let common::protocol::ProbeEvent::Host(_) = ev {
            found += 1;
            ui::status(&format!("Scanning … {found} found"));
        }
    });
    ui::status("");
    let res = res?;

    let vendors = Vendors::load_system();
    let id = store::network_id(res.gateway_mac.as_deref(), &res.info.net);
    let mut st = store::open(&id)?;
    let first_scan = st.data.devices.is_empty();
    let now = chrono::Local::now();
    let stamp = now.format("%Y-%m-%d %H:%M").to_string();

    let mut devices: Vec<Device> = res
        .hosts
        .iter()
        .map(|h| Device {
            ip: Some(h.ip),
            mac: Some(h.mac.clone()),
            vendor: vendors.lookup(&h.mac).unwrap_or_default().to_string(),
            rtt_ms: h.rtt_ms,
            gateway: Some(h.ip) == res.info.gateway,
            ..Default::default()
        })
        .collect();
    devices.push(Device {
        ip: Some(res.info.ip),
        mac: res.info.mac.clone(),
        vendor: res.info.mac.as_deref().and_then(|m| vendors.lookup(m)).unwrap_or_default().to_string(),
        name: hostname(),
        own: true,
        ..Default::default()
    });

    for d in &mut devices {
        let key = d.ident();
        let known = st.data.devices.contains_key(&key);
        let rec = st
            .data
            .devices
            .entry(key)
            .or_insert_with(|| store::Record { first_seen: stamp.clone(), ..Default::default() });
        rec.last_seen = stamp.clone();
        rec.ip = d.ip;
        if !d.vendor.is_empty() {
            rec.vendor = d.vendor.clone();
        }
        if !d.name.is_empty() {
            rec.name = d.name.clone();
        }
        d.new = !known && !first_scan;
        d.ignored = rec.ignored;
        d.first_seen = rec.first_seen.clone();
    }
    devices.sort_by_key(Device::sort_key);

    st.data.net = res.info.net.to_string();
    st.data.gateway = res.info.gateway;
    st.data.gateway_mac = res.gateway_mac.clone();
    st.data.last_scan = stamp;
    st.save()?;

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
    history::save(&snapshot)?;
    Ok(Outcome { snapshot, first_scan })
}

fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname").map(|s| s.trim().to_string()).unwrap_or_default()
}
