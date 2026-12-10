//! Die Befehle, die die Oberfläche aufruft (`invoke("…")` in `src/api.ts`).
//!
//! Jeder Befehl gibt bei Fehlern einen lesbaren Text zurück. Lange Arbeiten (Scan, Ports)
//! laufen auf einem eigenen Thread und melden Fortschritt über einen `Channel`.

use std::collections::{BTreeMap, HashMap};
use std::net::Ipv4Addr;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use common::protocol::ProbeEvent;
use netscan::sanitize::clean;
use netscan::{config, expect, filter, history, ports, scan, store, vendor, wol};
use serde::{Deserialize, Serialize};
use tauri::State;
use tauri::ipc::Channel;

use crate::dto::{self, DeviceRow, PortEvent, ScanEvent};

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    // anyhow mit `{:#}`: die ganze Ursachenkette in einer Zeile.
    format!("{e:#}")
}

fn anyhow_err(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// Zustand der laufenden Sitzung.
#[derive(Default)]
pub struct AppState {
    scanning: Arc<AtomicBool>,
    cancel_scan: Arc<AtomicBool>,
    cancel_ports: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    /// Antwortzeiten aus dem letzten Scan, pro Netz: Geräteschlüssel → ms.
    rtt: Arc<Mutex<HashMap<String, BTreeMap<String, f32>>>>,
}

/// Netz, mit dem der Rechner gerade verbunden ist.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentNet {
    pub id: String,
    pub dev: String,
    pub ip: Ipv4Addr,
    pub net: String,
    pub gateway: Option<Ipv4Addr>,
    pub known: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub current: Option<CurrentNet>,
    /// Warum es kein aktuelles Netz gibt (z. B. kein Netzwerk).
    pub current_error: Option<String>,
    pub networks: Vec<dto::NetworkSummary>,
}

fn current_net() -> Result<CurrentNet, String> {
    let (id, cur) = store::current_id().map_err(anyhow_err)?;
    Ok(CurrentNet {
        known: store::exists(&id),
        id,
        dev: clean(&cur.dev),
        ip: cur.ip,
        net: cur.net.to_string(),
        gateway: cur.gateway,
    })
}

#[tauri::command]
pub fn overview() -> CmdResult<Overview> {
    let current = current_net();
    let current_id = current.as_ref().ok().map(|c| c.id.clone());
    let networks = store::load_all()
        .map_err(anyhow_err)?
        .iter()
        .map(|st| {
            let scans = history::list(&st.id).map(|l| l.len()).unwrap_or(0);
            dto::summary(st, scans, current_id.as_deref() == Some(st.id.as_str()))
        })
        .collect();
    let (current, current_error) = match current {
        Ok(c) => (Some(c), None),
        Err(e) => (None, Some(e)),
    };
    Ok(Overview { current, current_error, networks })
}

fn load_store(id: &str) -> CmdResult<Option<store::NetworkStore>> {
    if !store::exists(id) {
        return Ok(None);
    }
    Ok(Some(store::open(id).map_err(anyhow_err)?.data.clone()))
}

fn rows(state: &AppState, id: &str) -> CmdResult<Vec<DeviceRow>> {
    let Some(st) = load_store(id)? else { return Ok(Vec::new()) };
    let own_mac = match store::current_id() {
        Ok((cur_id, cur)) if cur_id == id => common::netinfo::mac_of(&cur.dev),
        _ => None,
    };
    let rtt = state.rtt.lock().map_err(err)?.get(id).cloned().unwrap_or_default();
    Ok(dto::rows_from_store(&st, &dto::RowContext { own_mac, rtt }))
}

#[tauri::command]
pub fn devices(state: State<'_, AppState>, network_id: String) -> CmdResult<Vec<DeviceRow>> {
    rows(&state, &network_id)
}

/// Schlüssel der Geräte, auf die ein Filter (Syntax wie `netscan find`, mit `@gespeichert`) passt.
#[tauri::command]
pub fn filter_keys(state: State<'_, AppState>, network_id: String, filter: String) -> CmdResult<Vec<String>> {
    let cfg = config::load().map_err(anyhow_err)?;
    let words: Vec<String> = filter.split_whitespace().map(String::from).collect();
    let words = config::expand(&words, &cfg).map_err(|e| e.0)?;
    let f = filter::Filter::parse(&words).map_err(|e| e.0)?;
    Ok(rows(&state, &network_id)?
        .iter()
        .filter(|r| f.matches(&dto::device_from_row(r)))
        .map(|r| r.key.clone())
        .collect())
}

#[tauri::command]
pub fn saved_filters() -> CmdResult<BTreeMap<String, String>> {
    Ok(config::load().map_err(anyhow_err)?.filters)
}

#[tauri::command]
pub async fn scan(
    state: State<'_, AppState>,
    request: dto::ScanRequest,
    on_event: Channel<ScanEvent>,
) -> CmdResult<dto::ScanSummary> {
    let opts = request.options()?;
    if state.scanning.swap(true, Ordering::SeqCst) {
        return Err("a scan is already running".into());
    }
    state.cancel_scan.store(false, Ordering::SeqCst);
    let cancel = state.cancel_scan.clone();
    let rtt = state.rtt.clone();
    let job = tauri::async_runtime::spawn_blocking(move || run_scan(&opts, &on_event, &cancel, &rtt)).await;
    state.scanning.store(false, Ordering::SeqCst);
    job.map_err(err)?
}

fn run_scan(
    opts: &scan::Options,
    events: &Channel<ScanEvent>,
    cancel: &AtomicBool,
    rtt: &Mutex<HashMap<String, BTreeMap<String, f32>>>,
) -> CmdResult<dto::ScanSummary> {
    let vendors = vendor::Vendors::load_system();
    let out = scan::run(opts, |p| {
        let ev = match p {
            scan::Progress::Probe(ProbeEvent::Net(n)) => {
                Some(ScanEvent::Net { net: n.net.to_string(), dev: clean(&n.dev), ip: n.ip })
            }
            scan::Progress::Probe(ProbeEvent::Host(h)) => Some(ScanEvent::Host {
                ip: h.ip,
                mac: h.mac.clone(),
                vendor: clean(vendors.lookup(&h.mac).unwrap_or_default()),
            }),
            scan::Progress::Names(count) => Some(ScanEvent::Names { count }),
            scan::Progress::Probe(_) => None,
        };
        if let Some(ev) = ev {
            // Ist das Fenster schon zu, ist das egal.
            let _ = events.send(ev);
        }
        if cancel.load(Ordering::SeqCst) { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    })
    .map_err(anyhow_err)?;
    let snap = &out.snapshot;
    let expected_ok = if out.partial || !out.complete { Vec::new() } else { confirm_expected(&out)? };
    let times: BTreeMap<String, f32> = snap.devices.iter().filter_map(|d| Some((d.ident(), d.rtt_ms?))).collect();
    if let Ok(mut map) = rtt.lock() {
        map.insert(snap.network_id.clone(), times);
    }
    Ok(dto::ScanSummary {
        network_id: snap.network_id.clone(),
        label: clean(&snap.label),
        found: snap.devices.len(),
        new: snap.devices.iter().filter(|d| d.new).count(),
        offline: out.offline.len(),
        duration_ms: u64::try_from(out.duration.as_millis()).unwrap_or(u64::MAX),
        partial: out.partial,
        complete: out.complete,
        first_scan: out.first_scan,
        note: clean(&snap.note),
        migrated: out.migrated.clone(),
        conflicts: out.conflicts.clone(),
        expected_ok,
    })
}

/// Gleicht nach einem vollständigen Scan die erwarteten Geräte ab; liefert die Namen der
/// Einträge, die dabei zum ersten Mal bestätigt wurden.
fn confirm_expected(out: &scan::Outcome) -> CmdResult<Vec<String>> {
    let mut st = store::open(&out.snapshot.network_id).map_err(anyhow_err)?;
    if st.data.expected.is_empty() {
        return Ok(Vec::new());
    }
    let before: Vec<String> = st.data.expected.iter().filter(|e| e.done.is_none()).map(|e| e.name.clone()).collect();
    let own = out.snapshot.devices.iter().find(|d| d.own).map(netscan::device::Device::ident);
    let rows = expect::check_all(&mut st.data, &[], &out.conflicts, own.as_deref(), &now());
    st.save().map_err(anyhow_err)?;
    Ok(rows.into_iter().filter(|(e, s)| s.is_ok() && before.contains(&e.name)).map(|(e, _)| clean(&e.name)).collect())
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

/// Schlüssel des eigenen Rechners, wenn `network_id` das aktuelle Netz ist.
fn own_key_for(network_id: &str) -> Option<String> {
    let (id, cur) = store::current_id().ok()?;
    (id == network_id).then(|| common::netinfo::mac_of(&cur.dev).and_then(|m| common::netinfo::normalize_mac(&m)))?
}

#[tauri::command]
pub fn expected(network_id: String) -> CmdResult<Vec<dto::ExpectedRow>> {
    let st = store::open(&network_id).map_err(anyhow_err)?;
    let mut data = st.data.clone();
    let conflicts = expect::stored_conflicts(&data);
    let rows = expect::check_all(&mut data, &[], &conflicts, own_key_for(&network_id).as_deref(), &now());
    Ok(dto::expected_rows(&data, &rows))
}

#[tauri::command]
pub fn expect_add(
    network_id: String,
    name: String,
    ip: Ipv4Addr,
    mac: Option<String>,
    note: String,
) -> CmdResult<Vec<dto::ExpectedRow>> {
    {
        let mut st = store::open(&network_id).map_err(anyhow_err)?;
        let mac = mac.filter(|m| !m.trim().is_empty());
        expect::add(&mut st.data, &name, ip, mac.as_deref(), &note, &now()).map_err(anyhow_err)?;
        st.save().map_err(anyhow_err)?;
    }
    expected(network_id)
}

#[tauri::command]
pub fn expect_remove(network_id: String, name: String) -> CmdResult<Vec<dto::ExpectedRow>> {
    {
        let mut st = store::open(&network_id).map_err(anyhow_err)?;
        expect::remove(&mut st.data, &name);
        st.save().map_err(anyhow_err)?;
    }
    expected(network_id)
}

/// Bestätigt „ok“-Einträge im gespeicherten Stand (übernimmt den Namen als Alias).
#[tauri::command]
pub fn expect_confirm(network_id: String) -> CmdResult<Vec<dto::ExpectedRow>> {
    {
        let mut st = store::open(&network_id).map_err(anyhow_err)?;
        let conflicts = expect::stored_conflicts(&st.data);
        expect::check_all(&mut st.data, &[], &conflicts, own_key_for(&network_id).as_deref(), &now());
        st.save().map_err(anyhow_err)?;
    }
    expected(network_id)
}

#[tauri::command]
pub fn free_ips(network_id: String, all: bool) -> CmdResult<Vec<netscan::free::FreeIp>> {
    let st = store::open(&network_id).map_err(anyhow_err)?;
    let net: common::Net4 = st.data.net.parse().map_err(err)?;
    let own = match store::current_id() {
        Ok((id, cur)) if id == network_id => cur.ip,
        _ => Ipv4Addr::UNSPECIFIED,
    };
    Ok(netscan::free::free(&net, &st.data.devices, &st.data.last_scan, own, st.data.gateway, all))
}

#[tauri::command]
pub fn export_data(path: String, history: bool) -> CmdResult<usize> {
    let b = netscan::export::build(history, None).map_err(anyhow_err)?;
    let bytes = serde_json::to_vec_pretty(&b).map_err(err)?;
    std::fs::write(&path, bytes).map_err(|e| format!("cannot write {path}: {e}"))?;
    Ok(b.networks.iter().map(|n| n.devices.len()).sum())
}

#[tauri::command]
pub fn import_data(path: String, dry_run: bool) -> CmdResult<netscan::export::Report> {
    let bytes = std::fs::read(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let b = netscan::export::parse(&bytes).map_err(anyhow_err)?;
    netscan::export::import(&b, dry_run).map_err(anyhow_err)
}

#[tauri::command]
pub fn cancel_scan(state: State<'_, AppState>) {
    state.cancel_scan.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub fn history_list(network_id: String) -> CmdResult<Vec<dto::HistoryEntry>> {
    let snaps: Vec<_> = history::list(&network_id).map_err(anyhow_err)?.into_iter().map(|(_, s)| s).collect();
    Ok(dto::history_entries(&snaps))
}

fn snapshot_at(network_id: &str, index: usize) -> CmdResult<history::Snapshot> {
    history::list(network_id)
        .map_err(anyhow_err)?
        .into_iter()
        .nth(index)
        .map(|(_, s)| s)
        .ok_or_else(|| format!("there is no saved scan number {}", index + 1))
}

#[tauri::command]
pub fn history_snapshot(network_id: String, index: usize) -> CmdResult<dto::SnapshotInfo> {
    Ok(dto::snapshot_info(index, &snapshot_at(&network_id, index)?))
}

/// Vergleicht zwei gespeicherte Scans (0 = neuester). `before` ist der ältere.
#[tauri::command]
pub fn compare(network_id: String, before: usize, after: usize) -> CmdResult<dto::Comparison> {
    let old = snapshot_at(&network_id, before)?;
    let new = snapshot_at(&network_id, after)?;
    Ok(dto::comparison(&old, &new))
}

/// Öffnet den Speicher eines Netzes, ändert ihn und speichert.
fn edit_store(network_id: &str, change: impl FnOnce(&mut store::NetworkStore) -> CmdResult<()>) -> CmdResult<()> {
    if !store::exists(network_id) {
        return Err("this network has no saved data yet – scan it first".into());
    }
    let mut st = store::open(network_id).map_err(anyhow_err)?;
    change(&mut st.data)?;
    st.save().map_err(anyhow_err)
}

fn record<'a>(st: &'a mut store::NetworkStore, key: &str) -> CmdResult<&'a mut store::Record> {
    st.devices.get_mut(key).ok_or_else(|| "this device is not known on this network".to_string())
}

#[tauri::command]
pub fn set_alias(network_id: String, key: String, alias: String) -> CmdResult<()> {
    let alias = clean(alias.trim());
    if alias.chars().count() > 64 {
        return Err("the name is too long (at most 64 characters)".into());
    }
    edit_store(&network_id, |st| {
        let taken = st.devices.iter().any(|(k, r)| {
            *k != key && !alias.is_empty() && r.alias.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&alias))
        });
        if taken {
            return Err(format!("another device is already called '{alias}'"));
        }
        record(st, &key)?.alias = (!alias.is_empty()).then_some(alias);
        Ok(())
    })
}

#[tauri::command]
pub fn set_ignored(network_id: String, keys: Vec<String>, ignored: bool) -> CmdResult<()> {
    edit_store(&network_id, |st| {
        for key in &keys {
            record(st, key)?.ignored = ignored;
        }
        Ok(())
    })
}

#[tauri::command]
pub fn set_skip(network_id: String, skip: bool) -> CmdResult<()> {
    edit_store(&network_id, |st| {
        st.skip = skip;
        Ok(())
    })
}

#[tauri::command]
pub fn rename_network(network_id: String, label: String) -> CmdResult<()> {
    let label = clean(label.trim());
    if label.chars().count() > 64 {
        return Err("the name is too long (at most 64 characters)".into());
    }
    edit_store(&network_id, |st| {
        st.label = (!label.is_empty()).then_some(label);
        Ok(())
    })
}

#[tauri::command]
pub fn wake(mac: String) -> CmdResult<Vec<String>> {
    wol::send(&mac).map_err(anyhow_err)
}

#[tauri::command]
pub fn port_categories() -> CmdResult<Vec<ports::Category>> {
    ports::categories().map_err(anyhow_err)
}

/// Speichert die eigenen Kategorien (nur `custom`, die eingebauten bleiben fest).
#[tauri::command]
pub fn save_port_categories(custom: Vec<CategoryInput>) -> CmdResult<Vec<ports::Category>> {
    let cats = custom
        .into_iter()
        .map(|c| {
            let name = c.name.trim().to_lowercase();
            if !ports::valid_name(&name) {
                return Err(format!("'{}' is not a valid name (a-z, 0-9, - and _)", clean(&name)));
            }
            let ports = ports::parse_ports(&c.ports).map_err(|e| format!("{name}: {e}"))?;
            Ok(ports::Category { name, ports, custom: true })
        })
        .collect::<CmdResult<Vec<_>>>()?;
    let mut names: Vec<&str> = cats.iter().map(|c| c.name.as_str()).collect();
    names.sort_unstable();
    if names.windows(2).any(|w| w[0] == w[1]) {
        return Err("two categories have the same name".into());
    }
    ports::save_custom(&cats).map_err(anyhow_err)?;
    ports::categories().map_err(anyhow_err)
}

#[derive(Debug, Deserialize)]
pub struct CategoryInput {
    pub name: String,
    /// `22, 80-90`
    pub ports: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortRequest {
    pub network_id: String,
    pub key: String,
    pub ip: Ipv4Addr,
    #[serde(default)]
    pub categories: Vec<String>,
    /// Eigene Angabe, z. B. `22, 8000-8100`.
    #[serde(default)]
    pub ports: String,
}

#[tauri::command]
pub async fn scan_ports(
    state: State<'_, AppState>,
    request: PortRequest,
    on_event: Channel<PortEvent>,
) -> CmdResult<dto::PortResult> {
    let cats = ports::categories().map_err(anyhow_err)?;
    let spec = request.ports.trim();
    if request.categories.is_empty() && spec.is_empty() {
        return Err("choose a category or enter ports".into());
    }
    let list = ports::select(&cats, &request.categories, (!spec.is_empty()).then_some(spec)).map_err(anyhow_err)?;
    ports::check_target(request.ip).map_err(anyhow_err)?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut slot = state.cancel_ports.lock().map_err(err)?;
        if let Some(old) = slot.replace(cancel.clone()) {
            old.store(true, Ordering::SeqCst); // nur eine Prüfung zur Zeit
        }
    }
    let ip = request.ip;
    let flag = cancel.clone();
    let (checked, open) = tauri::async_runtime::spawn_blocking(move || {
        let open = ports::scan(ip, &list, ports::TIMEOUT, &flag, |p| {
            let ev = match p {
                ports::Progress::Open(port) => PortEvent::Open { port, service: ports::service(port).into() },
                ports::Progress::Checked(done, total) => PortEvent::Checked { done, total },
            };
            let _ = on_event.send(ev); // Fenster zu: egal
        });
        (list, open)
    })
    .await
    .map_err(err)?;
    let cancelled = cancel.load(Ordering::SeqCst);
    // Nur ein vollständiges Ergebnis beim Gerät merken; ein abgebrochenes wäre lückenhaft.
    if !cancelled && store::exists(&request.network_id) {
        edit_store(&request.network_id, |st| {
            if let Some(rec) = st.devices.get_mut(&request.key) {
                ports::remember(rec, &checked, &open);
            }
            Ok(())
        })?;
    }
    Ok(dto::PortResult {
        ip,
        checked: checked.len(),
        open: open.iter().map(|&port| dto::OpenPort { port, service: ports::service(port).into() }).collect(),
        cancelled,
    })
}

#[tauri::command]
pub fn cancel_ports(state: State<'_, AppState>) -> CmdResult<()> {
    if let Some(c) = state.cancel_ports.lock().map_err(err)?.as_ref() {
        c.store(true, Ordering::SeqCst);
    }
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub version: &'static str,
    /// `linux` oder `windows` – die Oberfläche zeigt danach passende Hinweise.
    pub os: &'static str,
    pub probe_path: &'static str,
    pub probe_found: bool,
    pub config_path: Option<String>,
    pub ports_path: Option<String>,
    pub state_dir: Option<String>,
    pub history_keep: usize,
}

#[tauri::command]
pub fn info() -> Info {
    Info {
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        probe_path: netscan::probe::PROBE_PATH,
        probe_found: std::path::Path::new(netscan::probe::PROBE_PATH).is_file(),
        config_path: config::path().map(|p| p.display().to_string()),
        ports_path: ports::path().map(|p| p.display().to_string()),
        state_dir: store::state_dir().ok().map(|p| p.display().to_string()),
        history_keep: history::keep(),
    }
}
