//! Speicherung pro Netz: bekannte Geräte, Ignore-Liste, Skip-Modus, Anzeigename.
//!
//! Eine JSON-Datei pro Netz unter `~/.local/state/netscan/networks/<netz-id>.json`.
//! Schreiben geschieht **atomar** (temporäre Datei + umbenennen) und unter einer
//! **Dateisperre**, damit zwei gleichzeitig laufende netscan nichts kaputt machen und ein
//! Ctrl+C mitten im Schreiben keine halbe Datei hinterlässt.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use common::Net4;
use common::netinfo::{self, Current};
use serde::{Deserialize, Serialize};

/// `$XDG_STATE_HOME/netscan`, sonst `~/.local/state/netscan` (Linux) bzw.
/// `%LOCALAPPDATA%\netscan\state` (Windows).
pub fn state_dir() -> Result<PathBuf> {
    if let Some(x) = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).filter(|p| p.is_absolute()) {
        return Ok(x.join("netscan"));
    }
    if cfg!(windows) {
        let local = env_dir("LOCALAPPDATA").ok_or_else(|| anyhow!("LOCALAPPDATA is not set"))?;
        return Ok(local.join("netscan").join("state"));
    }
    let home = env_dir("HOME").ok_or_else(|| anyhow!("HOME is not set"))?;
    Ok(home.join(".local/state/netscan"))
}

/// Ein Verzeichnis aus einer Umgebungsvariablen, nur wenn sie gesetzt und absolut ist.
pub(crate) fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
}

fn networks_dir() -> Result<PathBuf> {
    Ok(state_dir()?.join("networks"))
}

/// Schreibt `data` atomar nach `path`: erst in eine temporäre Datei daneben, dann umbenennen.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| anyhow!("invalid path"))?;
    let tmp = path.with_file_name(format!(".{name}.tmp-{}", std::process::id()));
    let result = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        fs::remove_file(&tmp).ok();
    }
    result.with_context(|| format!("cannot write {}", path.display()))
}

/// Ein bekanntes Gerät in einem Netz. Schlüssel in [`NetworkStore::devices`] ist die MAC (ohne MAC: die IP).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Record {
    pub first_seen: String,
    #[serde(default)]
    pub last_seen: String,
    #[serde(default)]
    pub ip: Option<Ipv4Addr>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ip6: Vec<Ipv6Addr>,
    #[serde(default)]
    pub vendor: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub ignored: bool,
    /// Offene TCP-Ports aus `netscan ports` bzw. der GUI (nur die zuletzt geprüften).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_ports: Vec<u16>,
    /// Wann zuletzt Ports geprüft wurden (`2026-12-08 14:03`), sonst leer.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ports_checked: String,
    /// Beim letzten Scan hatte ein anderes Gerät dieselbe IP.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub conflict: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NetworkStore {
    pub id: String,
    /// Eigener Name (`netscan net rename`).
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub net: String,
    #[serde(default)]
    pub gateway: Option<Ipv4Addr>,
    #[serde(default)]
    pub gateway_mac: Option<String>,
    /// Ignorierte Adressen gar nicht erst scannen.
    #[serde(default)]
    pub skip: bool,
    #[serde(default)]
    pub last_scan: String,
    #[serde(default)]
    pub devices: BTreeMap<String, Record>,
    /// Erwartete Geräte (`netscan expect`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expected: Vec<crate::expect::Expected>,
}

impl NetworkStore {
    pub fn display_name(&self) -> String {
        match &self.label {
            Some(l) if !l.is_empty() => l.clone(),
            _ => self.net.clone(),
        }
    }

    pub fn ignored_count(&self) -> usize {
        self.devices.values().filter(|r| r.ignored).count()
    }
}

/// Netz-ID: aus der MAC des Gateways (`gw-3c-a6-2f-00-11-22`), sonst aus dem Subnetz.
pub fn network_id(gateway_mac: Option<&str>, net: &Net4) -> String {
    match gateway_mac.and_then(netinfo::normalize_mac) {
        Some(mac) => format!("gw-{}", mac.replace(':', "-")),
        None => format!("net-{}-{}", net.addr(), net.prefix()),
    }
}

/// Ein geöffneter, gesperrter Speicher. Die Sperre endet, wenn der Wert verworfen wird.
pub struct Locked {
    _lock: File,
    path: PathBuf,
    pub data: NetworkStore,
}

impl Locked {
    pub fn save(&self) -> Result<()> {
        write_atomic(&self.path, &serde_json::to_vec_pretty(&self.data)?)
    }
}

/// Netz-IDs werden zu Datei- und Ordnernamen: nur Buchstaben, Ziffern, `-` `.` `_`, kein `.` vorn.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
        && !id.starts_with('.')
}

/// Öffnet (und sperrt) den Speicher eines Netzes. Gibt es noch keinen, ist er leer.
/// Ist die Datei kaputt, wird sie **nicht** überschrieben, sondern ein Fehler gemeldet.
pub fn open(id: &str) -> Result<Locked> {
    if !valid_id(id) {
        bail!("invalid network id: {id}");
    }
    let dir = networks_dir()?;
    fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(format!(".{id}.lock")))
        .context("cannot open lock file")?;
    lock.lock().context("cannot lock network data")?;
    let path = dir.join(format!("{id}.json"));
    let data = match fs::read(&path) {
        Ok(raw) => {
            let data: NetworkStore = serde_json::from_slice(&raw).with_context(|| {
                format!("{} is damaged – it was left untouched; move it away to start fresh", path.display())
            })?;
            data
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => NetworkStore { id: id.to_string(), ..Default::default() },
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    Ok(Locked { _lock: lock, path, data })
}

/// Gibt es für dieses Netz schon gespeicherte Daten?
pub fn exists(id: &str) -> bool {
    valid_id(id) && networks_dir().is_ok_and(|d| d.join(format!("{id}.json")).is_file())
}

/// Alle gespeicherten Netze (ungesperrt, nur zum Anzeigen).
pub fn load_all() -> Result<Vec<NetworkStore>> {
    let Ok(entries) = fs::read_dir(networks_dir()?) else {
        return Ok(Vec::new());
    };
    let mut out: Vec<NetworkStore> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| serde_json::from_slice(&fs::read(p).ok()?).ok())
        .collect();
    out.sort_by(|a, b| b.last_scan.cmp(&a.last_scan));
    Ok(out)
}

/// Das aktuelle Netz ohne Scan: Gateway-MAC aus dem ARP-Cache (der Router steht dort praktisch
/// immer drin). Falls nicht, ein gespeichertes Netz mit gleichem Subnetz und Gateway.
pub fn current_id() -> Result<(String, Current)> {
    let cur = netinfo::detect().map_err(|e| anyhow!(e))?;
    if let Some(mac) = cur.gateway.and_then(netinfo::arp_cache_mac) {
        return Ok((network_id(Some(&mac), &cur.net), cur));
    }
    let net = cur.net.to_string();
    let known = load_all()?.into_iter().find(|s| s.net == net && s.gateway == cur.gateway);
    let id = known.map(|s| s.id).unwrap_or_else(|| network_id(None, &cur.net));
    Ok((id, cur))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_ids() {
        let net: Net4 = "192.168.178.0/24".parse().unwrap();
        assert_eq!(network_id(Some("3C:A6:2F:00:11:22"), &net), "gw-3c-a6-2f-00-11-22");
        assert_eq!(network_id(None, &net), "net-192.168.178.0-24");
        assert!(valid_id(&network_id(None, &net)));
        assert!(!valid_id("../x") && !valid_id(".hidden") && !valid_id(""));
    }

    #[test]
    fn atomic_write_and_lock_roundtrip() {
        let dir = std::env::temp_dir().join(format!("netscan-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // SAFETY: Tests in diesem Modul setzen XDG_STATE_HOME nur hier; kein anderer Thread liest es.
        unsafe { std::env::set_var("XDG_STATE_HOME", &dir) };
        {
            assert!(!exists("gw-aa-bb-cc-dd-ee-ff"));
            let mut s = open("gw-aa-bb-cc-dd-ee-ff").unwrap();
            s.data.skip = true;
            s.data.devices.insert("aa:aa:aa:aa:aa:aa".into(), Record { ignored: true, ..Default::default() });
            s.save().unwrap();
        }
        let s = open("gw-aa-bb-cc-dd-ee-ff").unwrap();
        assert!(exists("gw-aa-bb-cc-dd-ee-ff") && s.data.skip && s.data.ignored_count() == 1);
        drop(s);
        fs::write(dir.join("netscan/networks/gw-aa-bb-cc-dd-ee-ff.json"), b"{kaputt").unwrap();
        let err = open("gw-aa-bb-cc-dd-ee-ff").err().unwrap().to_string();
        assert!(err.contains("damaged"), "{err}");
        fs::remove_dir_all(&dir).ok();
    }
}
