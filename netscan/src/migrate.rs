//! Übernahme der Daten der alten Python-Version (`netscan-void-install.sh`).
//!
//! Die alte Version legte pro Netz zwei Dateien in `~/.local/state/netscan/` ab, benannt nach
//! WLAN-Name und Subnetz, z. B. `known-MeinWLAN-192.168.178.0_24.json`:
//!
//! - `known-<key>.json`:   `{ "<mac oder ip>": "2026-05-01T14:03", … }` – erste Sichtung
//! - `ignored-<key>.json`: `{ "skip": false, "devices": { "<mac oder ip>": {"ip": …, "since": …} } }`
//!
//! Übernommen werden erste Sichtung, Ignore-Liste und Skip-Modus, keine Namen (die werden neu
//! aufgelöst). Danach werden die alten Dateien in `*.migrated` umbenannt.
//! Den alten Verlauf (`history/scan-*.csv`) übernehmen wir nicht: er ist keinem Netz zugeordnet.

use std::collections::BTreeMap;
use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use common::Net4;
use common::netinfo::normalize_mac;
use serde::Deserialize;

use crate::store::{self, NetworkStore, Record};

#[derive(Debug, Default, Deserialize)]
struct OldIgnore {
    #[serde(default)]
    skip: bool,
    #[serde(default)]
    devices: BTreeMap<String, OldDevice>,
}

#[derive(Debug, Default, Deserialize)]
struct OldDevice {
    #[serde(default)]
    ip: Option<String>,
    #[serde(default)]
    since: Option<String>,
}

/// Ein Datensatz der alten Version (Schlüssel wie `MeinWLAN-192.168.178.0_24`).
#[derive(Debug, Clone, PartialEq)]
pub struct OldSet {
    pub key: String,
    pub known: Option<PathBuf>,
    pub ignored: Option<PathBuf>,
}

/// Alle noch nicht übernommenen alten Datensätze.
pub fn find_old() -> Vec<OldSet> {
    let Ok(dir) = store::state_dir() else { return Vec::new() };
    let Ok(entries) = fs::read_dir(&dir) else { return Vec::new() };
    let mut sets: BTreeMap<String, OldSet> = BTreeMap::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".json") else { continue };
        let (key, is_known) = if let Some(k) = stem.strip_prefix("known-") {
            (k, true)
        } else if let Some(k) = stem.strip_prefix("ignored-") {
            (k, false)
        } else {
            continue;
        };
        let set =
            sets.entry(key.to_string()).or_insert_with(|| OldSet { key: key.to_string(), known: None, ignored: None });
        if is_known {
            set.known = Some(e.path());
        } else {
            set.ignored = Some(e.path());
        }
    }
    sets.into_values().collect()
}

/// Passt der alte Schlüssel zum Subnetz? (`…-192.168.178.0_24`)
pub fn key_matches(key: &str, net: &Net4) -> bool {
    key.ends_with(&format!("-{}", net.to_string().replace('/', "_")))
}

/// `2026-05-01T14:03` → `2026-05-01 14:03`
fn since(s: &str) -> String {
    s.replacen('T', " ", 1).chars().take(16).collect()
}

fn store_key(ident: &str) -> Option<String> {
    normalize_mac(ident).or_else(|| ident.parse::<Ipv4Addr>().ok().map(|i| i.to_string()))
}

fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T> {
    let raw = fs::read(p).with_context(|| format!("cannot read {}", p.display()))?;
    serde_json::from_slice(&raw).with_context(|| format!("{} is damaged – it was not imported", p.display()))
}

/// Übernimmt einen alten Datensatz in `data`. Gibt eine Zusammenfassung zurück.
///
/// Erst werden beide Dateien vollständig gelesen; ist eine kaputt, bleibt `data` unverändert.
/// Die alten Dateien werden hier **nicht** umbenannt – das macht [`mark_done`], nachdem der neue
/// Speicher sicher geschrieben ist.
pub fn import(set: &OldSet, data: &mut NetworkStore) -> Result<String> {
    let known: Option<BTreeMap<String, String>> = set.known.as_deref().map(read_json).transpose()?;
    let ignored: Option<OldIgnore> = set.ignored.as_deref().map(read_json).transpose()?;
    let mut known_n = 0;
    let mut ignored_n = 0;
    if let Some(map) = known {
        for (ident, first) in map {
            let Some(key) = store_key(&ident) else { continue };
            let rec = data
                .devices
                .entry(key.clone())
                .or_insert_with(|| Record { first_seen: since(&first), ..Default::default() });
            if rec.ip.is_none() {
                rec.ip = ident.parse().ok();
            }
            known_n += 1;
        }
    }
    if let Some(ign) = ignored {
        data.skip |= ign.skip;
        for (ident, d) in ign.devices {
            let Some(key) = store_key(&ident) else { continue };
            let rec = data.devices.entry(key).or_insert_with(|| Record {
                first_seen: d.since.as_deref().map(since).unwrap_or_default(),
                ..Default::default()
            });
            rec.ignored = true;
            if rec.ip.is_none() {
                rec.ip = d.ip.as_deref().and_then(|i| i.parse().ok());
            }
            ignored_n += 1;
        }
    }
    Ok(format!(
        "Imported from the old netscan ({}): {known_n} known device(s), {ignored_n} on the ignore list.",
        set.key
    ))
}

/// Benennt die alten Dateien in `*.migrated` um – erst aufrufen, wenn der neue Speicher gespeichert ist.
pub fn mark_done(set: &OldSet) {
    for p in [&set.known, &set.ignored].into_iter().flatten() {
        let mut to = p.clone().into_os_string();
        to.push(".migrated");
        fs::rename(p, to).ok();
    }
}

/// Ergebnis der automatischen Übernahme: Meldung und – falls übernommen – der Datensatz,
/// dessen Dateien nach dem Speichern mit [`mark_done`] umbenannt werden.
pub struct Auto {
    pub message: String,
    pub imported: Option<OldSet>,
}

/// Beim ersten Scan eines Netzes: genau ein passender alter Datensatz → übernehmen;
/// mehrere (gleiches Subnetz in verschiedenen WLANs) → nur Hinweis.
pub fn auto(data: &mut NetworkStore, net: &Net4) -> Option<Auto> {
    let matching: Vec<OldSet> = find_old().into_iter().filter(|s| key_matches(&s.key, net)).collect();
    match matching.as_slice() {
        [] => None,
        [one] => Some(match import(one, data) {
            Ok(message) => Auto { message, imported: Some(one.clone()) },
            Err(e) => {
                Auto { message: format!("Old netscan data {} could not be imported: {e:#}", one.key), imported: None }
            }
        }),
        many => Some(Auto {
            message: format!(
                "Old netscan data found for several networks with this subnet ({}). Import one with: netscan migrate NAME",
                many.iter().map(|s| s.key.as_str()).collect::<Vec<_>>().join(", ")
            ),
            imported: None,
        }),
    }
}

/// `netscan migrate [NAME]`
pub fn command(key: Option<&str>) -> Result<()> {
    let sets = find_old();
    let Some(key) = key else {
        if sets.is_empty() {
            println!("No data of the old netscan found.");
        } else {
            println!("Data of the old netscan (import into the current network with: netscan migrate NAME):");
            for s in &sets {
                println!("  {}", s.key);
            }
        }
        return Ok(());
    };
    let Some(set) = sets.iter().find(|s| s.key == key) else {
        bail!("no old data called '{key}' – list them with: netscan migrate");
    };
    let (id, _) = store::current_id()?;
    let mut st = store::open(&id)?;
    let msg = import(set, &mut st.data)?;
    st.save()?;
    mark_done(set);
    println!("{msg}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_dates() {
        let net: Net4 = "192.168.178.0/24".parse().unwrap();
        assert!(key_matches("MeinWLAN-192.168.178.0_24", &net));
        assert!(key_matches("lan-192.168.178.0_24", &net));
        assert!(!key_matches("lan-192.168.17.0_24", &net));
        assert_eq!(since("2026-05-01T14:03"), "2026-05-01 14:03");
        assert_eq!(store_key("B8:27:EB:12:34:56").as_deref(), Some("b8:27:eb:12:34:56"));
        assert_eq!(store_key("192.168.178.5").as_deref(), Some("192.168.178.5"));
        assert_eq!(store_key("../etc"), None);
    }

    #[test]
    fn imports_old_files() {
        let dir = std::env::temp_dir().join(format!("netscan-migrate-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let known = dir.join("known-lan-10.0.0.0_24.json");
        let ignored = dir.join("ignored-lan-10.0.0.0_24.json");
        fs::write(&known, r#"{"aa:bb:cc:dd:ee:ff": "2026-01-02T03:04", "10.0.0.9": "2026-01-05T00:00", "x": "y"}"#)
            .unwrap();
        fs::write(
            &ignored,
            r#"{"skip": true, "devices": {"aa:bb:cc:dd:ee:ff": {"ip": "10.0.0.7", "since": "2026-01-02T03:04"}}}"#,
        )
        .unwrap();
        let set = OldSet { key: "lan-10.0.0.0_24".into(), known: Some(known.clone()), ignored: Some(ignored.clone()) };
        let mut data = NetworkStore::default();
        let msg = import(&set, &mut data).unwrap();
        assert!(msg.contains("2 known") && msg.contains("1 on the ignore list"), "{msg}");
        assert!(data.skip);
        let r = &data.devices["aa:bb:cc:dd:ee:ff"];
        assert!(r.ignored && r.first_seen == "2026-01-02 03:04" && r.ip == Some(Ipv4Addr::new(10, 0, 0, 7)));
        assert_eq!(data.devices["10.0.0.9"].ip, Some(Ipv4Addr::new(10, 0, 0, 9)));
        assert!(known.exists(), "umbenannt wird erst nach dem Speichern");
        mark_done(&set);
        assert!(!known.exists() && dir.join("known-lan-10.0.0.0_24.json.migrated").exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn damaged_old_files_are_reported_and_kept() {
        let dir = std::env::temp_dir().join(format!("netscan-migrate-broken-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let known = dir.join("known-lan-10.0.0.0_24.json");
        let ignored = dir.join("ignored-lan-10.0.0.0_24.json");
        fs::write(&known, r#"{"aa:bb:cc:dd:ee:ff": "2026-01-02T03:04"}"#).unwrap();
        fs::write(&ignored, r#"{"skip": true, "devices": {,}}"#).unwrap();
        let set = OldSet { key: "lan-10.0.0.0_24".into(), known: Some(known.clone()), ignored: Some(ignored.clone()) };
        let mut data = NetworkStore::default();
        let err = import(&set, &mut data).unwrap_err();
        assert!(format!("{err:#}").contains("damaged"), "{err:#}");
        assert!(data.devices.is_empty() && !data.skip, "nichts halb übernommen");
        assert!(known.exists() && ignored.exists(), "alte Dateien bleiben unangetastet");
        fs::remove_dir_all(&dir).ok();
    }
}
