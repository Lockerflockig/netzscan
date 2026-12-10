//! Verlauf: die letzten Scans pro Netz (Standard 10) speichern, auflisten und vergleichen.
//!

use std::collections::HashMap;
use std::fs;
use std::net::Ipv4Addr;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::device::Device;
use crate::store;

/// So viele Scans werden pro Netz aufgehoben, wenn `config.toml` nichts anderes sagt
/// (`[history] keep = 20`).
pub const KEEP: usize = 10;

/// Wie viele Scans aufgehoben werden: aus der Konfiguration, sonst [`KEEP`].
pub fn keep() -> usize {
    crate::config::load().ok().and_then(|c| c.history.keep).unwrap_or(KEEP)
}

/// Ein gespeicherter Scan: Kopfdaten + alle Geräte (auch die auf der Ignore-Liste).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Snapshot {
    /// Ortszeit, z. B. `2026-12-08 14:03:12`.
    pub time: String,
    pub network_id: String,
    /// Anzeigename des Netzes (eigener Name oder Subnetz).
    pub label: String,
    pub net: String,
    pub dev: String,
    pub own_ip: Option<Ipv4Addr>,
    pub gateway: Option<Ipv4Addr>,
    #[serde(default)]
    pub note: String,
    /// Anzahl der Adressen, die wegen der Ignore-Liste nicht gescannt wurden.
    #[serde(default)]
    pub skipped: usize,
    pub devices: Vec<Device>,
}

fn dir(network_id: &str) -> Result<PathBuf> {
    // Die ID kann aus einer Exportdatei stammen – nie aus dem Datenordner hinaus.
    if !store::valid_id(network_id) {
        anyhow::bail!("invalid network id: {network_id}");
    }
    Ok(store::state_dir()?.join("history").join(network_id))
}

/// Speichert einen Scan und löscht alles außer den letzten [`keep()`].
pub fn save(snap: &Snapshot) -> Result<PathBuf> {
    let dir = dir(&snap.network_id)?;
    fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
    let path = dir.join(format!("scan-{stamp}.json"));
    store::write_atomic(&path, &serde_json::to_vec_pretty(snap)?)?;
    for (old, _) in list(&snap.network_id)?.into_iter().skip(keep()) {
        fs::remove_file(&old).ok();
    }
    Ok(path)
}

/// Dateiname eines gespeicherten Scans (`scan-….json`, ohne Pfadteile).
pub(crate) fn valid_file_name(name: &str) -> bool {
    name.starts_with("scan-")
        && name.ends_with(".json")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
}

/// Legt einen Scan aus einer Exportdatei unter seinem Namen ab, falls es ihn noch nicht gibt,
/// und kürzt danach auf [`keep()`]. `true`, wenn er neu war (und nicht gleich wieder wegfiel).
pub fn insert(network_id: &str, name: &str, snap: &Snapshot) -> Result<bool> {
    if !valid_file_name(name) {
        anyhow::bail!("invalid history file name in the export: {name}");
    }
    let dir = dir(network_id)?;
    let path = dir.join(name);
    if path.exists() {
        return Ok(false);
    }
    fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    store::write_atomic(&path, &serde_json::to_vec_pretty(snap)?)?;
    for (old, _) in list(network_id)?.into_iter().skip(keep()) {
        fs::remove_file(&old).ok();
    }
    Ok(path.exists())
}

/// Alle gespeicherten Scans eines Netzes, neuester zuerst. Unlesbare Dateien werden übersprungen.
pub fn list(network_id: &str) -> Result<Vec<(PathBuf, Snapshot)>> {
    let dir = dir(network_id)?;
    let Ok(entries) = fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("scan-") && n.ends_with(".json"))
        })
        .collect();
    files.sort();
    files.reverse();
    Ok(files
        .into_iter()
        .filter_map(|p| {
            let snap = serde_json::from_slice::<Snapshot>(&fs::read(&p).ok()?).ok()?;
            Some((p, snap))
        })
        .collect())
}

/// Ergebnis eines Vergleichs zweier Scans.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Diff {
    /// Im neuen Scan, aber nicht im alten.
    pub added: Vec<Device>,
    /// Im alten Scan, aber nicht mehr im neuen.
    pub gone: Vec<Device>,
    /// In beiden, aber mit anderer IP-Adresse.
    pub moved: Vec<Moved>,
}

/// Ein Gerät, das seine IP-Adresse gewechselt hat.
#[derive(Debug, PartialEq, Serialize)]
pub struct Moved {
    pub before: Device,
    pub after: Device,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.gone.is_empty() && self.moved.is_empty()
    }
}

/// Vergleicht zwei Scans.
///
/// - „Dasselbe Gerät“ heißt: gleiches `device.ident()` (die MAC, ohne MAC die IP).
/// - `added`: ident nur in `new`.  `gone`: ident nur in `old`.
/// - `moved`: ident in beiden, aber `ip` unterschiedlich → `Moved { before: alt, after: neu }`.
/// - Andere Unterschiede (Name, Hersteller, Antwortzeit …) zählen nicht.
/// - Jede der drei Listen ist nach `sort_key()` sortiert (bei `moved` nach `after`).
pub fn compare(old: &[Device], new: &[Device]) -> Diff {
    // ident → Gerät, damit jedes Nachschlagen nur einen Schritt kostet.
    let old_by_id: HashMap<String, &Device> = old.iter().map(|d| (d.ident(), d)).collect();
    let new_by_id: HashMap<String, &Device> = new.iter().map(|d| (d.ident(), d)).collect();

    let mut diff = Diff::default();
    for d in new {
        match old_by_id.get(&d.ident()) {
            None => diff.added.push(d.clone()),
            Some(before) if before.ip != d.ip => diff.moved.push(Moved { before: (*before).clone(), after: d.clone() }),
            Some(_) => {} // gleiches Gerät, gleiche IP
        }
    }
    diff.gone = old.iter().filter(|d| !new_by_id.contains_key(&d.ident())).cloned().collect();

    diff.added.sort_by_key(Device::sort_key);
    diff.gone.sort_by_key(Device::sort_key);
    diff.moved.sort_by_key(|m| m.after.sort_key());
    diff
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests. Ausführen: cargo test -p netscan history
// ─────────────────────────────────────────────────────────────────────────────
#[cfg(test)]
mod tests {

    #[test]
    fn network_id_from_an_export_cannot_leave_the_data_folder() {
        let err = insert("../../outside", "scan-20261210-101010-000.json", &Snapshot::default()).unwrap_err();
        assert!(format!("{err:#}").contains("invalid network id"), "{err:#}");
        assert!(list("../x").is_err());
    }
    use super::*;

    /// Kleines Hilfsmittel für die Tests: `dev("10.0.0.5", "aa:…")`, `""` = kein Wert.
    fn dev(ip: &str, mac: &str) -> Device {
        Device {
            ip: (!ip.is_empty()).then(|| ip.parse().unwrap()),
            mac: (!mac.is_empty()).then(|| mac.to_string()),
            ..Default::default()
        }
    }

    const A: &str = "aa:aa:aa:aa:aa:aa";
    const B: &str = "bb:bb:bb:bb:bb:bb";
    const C: &str = "cc:cc:cc:cc:cc:cc";

    #[test]
    fn identical_scans_have_no_differences() {
        let s = vec![dev("10.0.0.1", A), dev("10.0.0.2", B)];
        assert!(compare(&s, &s).is_empty());
    }

    #[test]
    fn new_device_is_added() {
        let old = vec![dev("10.0.0.1", A)];
        let new = vec![dev("10.0.0.1", A), dev("10.0.0.2", B)];
        let d = compare(&old, &new);
        assert_eq!(d.added, vec![dev("10.0.0.2", B)]);
        assert!(d.gone.is_empty() && d.moved.is_empty());
    }

    #[test]
    fn missing_device_is_gone() {
        let old = vec![dev("10.0.0.1", A), dev("10.0.0.2", B)];
        let new = vec![dev("10.0.0.1", A)];
        let d = compare(&old, &new);
        assert_eq!(d.gone, vec![dev("10.0.0.2", B)]);
        assert!(d.added.is_empty() && d.moved.is_empty());
    }

    #[test]
    fn changed_ip_is_moved() {
        let old = vec![dev("10.0.0.7", A)];
        let new = vec![dev("10.0.0.9", A)];
        let d = compare(&old, &new);
        assert_eq!(d.moved, vec![Moved { before: dev("10.0.0.7", A), after: dev("10.0.0.9", A) }]);
        assert!(d.added.is_empty() && d.gone.is_empty(), "ein Gerät mit neuer IP ist weder neu noch weg");
    }

    #[test]
    fn other_changes_do_not_count() {
        let old = vec![Device { name: "alt".into(), rtt_ms: Some(1.0), ..dev("10.0.0.1", A) }];
        let new = vec![Device { name: "neu".into(), vendor: "X".into(), rtt_ms: Some(9.0), ..dev("10.0.0.1", A) }];
        assert!(compare(&old, &new).is_empty());
    }

    #[test]
    fn devices_without_mac_are_matched_by_ip() {
        let old = vec![dev("10.0.0.9", "")];
        assert!(compare(&old, &[dev("10.0.0.9", "")]).is_empty());
        let d = compare(&old, &[dev("10.0.0.10", "")]);
        assert_eq!(d.added, vec![dev("10.0.0.10", "")]);
        assert_eq!(d.gone, vec![dev("10.0.0.9", "")]);
        assert!(d.moved.is_empty(), "ohne MAC gibt es kein ‚gleiches Gerät mit neuer IP‘");
    }

    #[test]
    fn results_are_sorted_by_ip() {
        let old = vec![dev("10.0.0.50", C)];
        let new = vec![dev("10.0.0.20", B), dev("", "dd:dd:dd:dd:dd:dd"), dev("10.0.0.3", A)];
        let d = compare(&old, &new);
        assert_eq!(d.added, vec![dev("10.0.0.3", A), dev("10.0.0.20", B), dev("", "dd:dd:dd:dd:dd:dd")]);
        assert_eq!(d.gone, vec![dev("10.0.0.50", C)]);
    }

    #[test]
    fn empty_old_scan_means_everything_is_new() {
        let new = vec![dev("10.0.0.1", A), dev("10.0.0.2", B)];
        let d = compare(&[], &new);
        assert_eq!(d.added.len(), 2);
        assert!(d.gone.is_empty());
    }
}
