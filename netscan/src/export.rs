//! Export und Import des netscan-Wissens (für mehrere Rechner, auch Linux ↔ Windows).
//!
//! Eine JSON-Datei mit allen Netzen (Geräte, eigene Namen, Ignore-Liste, Erwartet), gespeicherten
//! Filtern, eigenen Port-Kategorien und auf Wunsch dem Verlauf. Der Import **führt zusammen**:
//! nichts Lokales wird überschrieben, Abweichungen werden gemeldet.

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::history::Snapshot;
use crate::store::{NetworkStore, Record};

/// Version des Dateiformats.
pub const FORMAT: u32 = 1;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Bundle {
    pub format: u32,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub networks: Vec<NetworkStore>,
    /// Gespeicherte Filter (`[filters]` in config.toml).
    #[serde(default)]
    pub filters: BTreeMap<String, String>,
    /// Eigene Port-Kategorien: Name → Ports (`"22, 80-90"`).
    #[serde(default)]
    pub port_categories: BTreeMap<String, String>,
    /// Verlauf: Netz-ID → (Dateiname, Scan).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub history: BTreeMap<String, Vec<(String, Snapshot)>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Report {
    pub networks_added: usize,
    pub devices_added: usize,
    pub devices_merged: usize,
    pub expected_added: usize,
    pub filters_added: usize,
    pub categories_added: usize,
    pub snapshots_added: usize,
    /// Was nicht übernommen wurde und warum.
    pub skipped: Vec<String>,
}

/// Sammelt alles für den Export. `only`: nur dieses Netz (ID oder Name).
pub fn build(with_history: bool, only: Option<&str>) -> Result<Bundle> {
    let mut networks = crate::store::load_all()?;
    if let Some(o) = only {
        networks.retain(|n| n.id == o || n.display_name().eq_ignore_ascii_case(o));
        if networks.is_empty() {
            bail!("no network '{o}' (see: netscan net list)");
        }
    }
    let mut history = BTreeMap::new();
    if with_history {
        for n in &networks {
            let snaps: Vec<(String, Snapshot)> = crate::history::list(&n.id)?
                .into_iter()
                .filter_map(|(p, s)| Some((p.file_name()?.to_str()?.to_string(), s)))
                .collect();
            history.insert(n.id.clone(), snaps);
        }
    }
    Ok(Bundle {
        format: FORMAT,
        created: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        networks,
        filters: crate::config::load()?.filters,
        port_categories: crate::ports::load_custom()?
            .into_iter()
            .map(|c| (c.name, crate::ports::format_ports(&c.ports)))
            .collect(),
        history,
    })
}

/// Übernimmt eine Exportdatei. Mit `dry_run` wird nur gezählt, nichts geschrieben.
pub fn import(b: &Bundle, dry_run: bool) -> Result<Report> {
    check(b)?;
    let mut report = Report::default();
    for inc in &b.networks {
        let mut st = crate::store::open(&inc.id)?;
        if !crate::store::exists(&inc.id) {
            report.networks_added += 1;
            st.data.id = inc.id.clone();
        }
        merge_network(&mut st.data, inc, &mut report);
        if !dry_run {
            st.save()?;
        }
    }
    if !b.filters.is_empty() {
        let path = crate::config::path().ok_or_else(|| anyhow::anyhow!("no folder for config.toml"))?;
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
        };
        match add_filters_to_toml(&text, &b.filters) {
            Ok((new_text, n)) => {
                report.filters_added = n;
                if n > 0 && !dry_run {
                    if let Some(dir) = path.parent() {
                        std::fs::create_dir_all(dir).ok();
                    }
                    crate::store::write_atomic(&path, new_text.as_bytes())?;
                }
            }
            Err(e) => report.skipped.push(format!("saved filters: {e:#}")),
        }
    }
    if !b.port_categories.is_empty() {
        let mut cats = crate::ports::load_custom()?;
        for (name, spec) in &b.port_categories {
            if cats.iter().any(|c| c.name.eq_ignore_ascii_case(name)) {
                continue;
            }
            match crate::ports::parse_ports(spec) {
                Ok(ports) if crate::ports::valid_name(name) => {
                    cats.push(crate::ports::Category { name: name.clone(), ports, custom: true });
                    report.categories_added += 1;
                }
                _ => report.skipped.push(format!("port category '{name}': invalid")),
            }
        }
        if report.categories_added > 0 && !dry_run {
            crate::ports::save_custom(&cats)?;
        }
    }
    for (id, snaps) in &b.history {
        for (name, snap) in snaps {
            if dry_run || crate::history::insert(id, name, snap)? {
                report.snapshots_added += 1;
            }
        }
    }
    Ok(report)
}

/// Prüft alle Netz-IDs der Datei, bevor etwas geschrieben wird.
pub fn check(b: &Bundle) -> Result<()> {
    for id in b.networks.iter().map(|n| n.id.as_str()).chain(b.history.keys().map(String::as_str)) {
        if !crate::store::valid_id(id) {
            bail!("the export file is damaged: invalid network id {id:?}");
        }
    }
    if let Some(name) = b.history.values().flatten().map(|(n, _)| n).find(|n| !crate::history::valid_file_name(n)) {
        bail!("the export file is damaged: invalid history file name {name:?}");
    }
    Ok(())
}

/// Liest eine Exportdatei und prüft die Version.
pub fn parse(bytes: &[u8]) -> Result<Bundle> {
    #[derive(Deserialize)]
    struct Head {
        format: u32,
    }
    let head: Head = serde_json::from_slice(bytes).context("this is not a netscan export file")?;
    if head.format > FORMAT {
        bail!("the export file is from a newer netscan (format {}) – update netscan first", head.format);
    }
    serde_json::from_slice(bytes).context("the export file is damaged")
}

/// Führt ein Netz aus der Datei in das lokale zusammen (rein, ohne Dateizugriff).
pub fn merge_network(local: &mut NetworkStore, incoming: &NetworkStore, report: &mut Report) {
    if local.label.as_deref().unwrap_or_default().is_empty() && incoming.label.is_some() {
        local.label = incoming.label.clone();
    }
    if local.net.is_empty() {
        local.net = incoming.net.clone();
    }
    local.gateway = local.gateway.or(incoming.gateway);
    if local.gateway_mac.is_none() {
        local.gateway_mac = incoming.gateway_mac.clone();
    }
    for (key, inc) in &incoming.devices {
        let alias_taken = |devices: &BTreeMap<String, Record>, alias: &str| {
            devices.iter().any(|(k, r)| k != key && r.alias.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(alias)))
        };
        let Some(loc) = local.devices.get(key).cloned() else {
            let mut r = inc.clone();
            if let Some(a) = &r.alias
                && alias_taken(&local.devices, a)
            {
                report.skipped.push(format!("name '{a}' for {key}: already used by another device here"));
                r.alias = None;
            }
            local.devices.insert(key.clone(), r);
            report.devices_added += 1;
            continue;
        };
        let mut m = merge_record(&loc, inc);
        match (&loc.alias, &inc.alias) {
            (None, Some(a)) if alias_taken(&local.devices, a) => {
                report.skipped.push(format!("name '{a}' for {key}: already used by another device here"));
            }
            (None, Some(a)) => m.alias = Some(a.clone()),
            (Some(l), Some(a)) if !l.eq_ignore_ascii_case(a) => {
                report.skipped.push(format!("{key} is called '{l}' here and '{a}' in the file – kept '{l}'"));
            }
            _ => {}
        }
        local.devices.insert(key.clone(), m);
        report.devices_merged += 1;
    }
    for e in &incoming.expected {
        if !local.expected.iter().any(|l| l.name.eq_ignore_ascii_case(&e.name)) {
            local.expected.push(e.clone());
            report.expected_added += 1;
        }
    }
}

/// Ein Gerät aus beiden Quellen: früheste erste, späteste letzte Sichtung; Adressen, Namen und
/// Ports von der neueren Sichtung, wenn vorhanden; Alias bleibt lokal (siehe [`merge_network`]).
fn merge_record(local: &Record, inc: &Record) -> Record {
    let newer = if inc.last_seen > local.last_seen { inc } else { local };
    let older = if std::ptr::eq(newer, inc) { local } else { inc };
    let pick = |a: &String, b: &String| if a.is_empty() { b.clone() } else { a.clone() };
    let first = [&local.first_seen, &inc.first_seen].into_iter().filter(|s| !s.is_empty()).min().cloned();
    let (ports, checked) = if inc.ports_checked > local.ports_checked {
        (inc.open_ports.clone(), inc.ports_checked.clone())
    } else {
        (local.open_ports.clone(), local.ports_checked.clone())
    };
    Record {
        first_seen: first.unwrap_or_default(),
        last_seen: newer.last_seen.clone(),
        ip: newer.ip.or(older.ip),
        ip6: if newer.ip6.is_empty() { older.ip6.clone() } else { newer.ip6.clone() },
        vendor: pick(&newer.vendor, &older.vendor),
        name: pick(&newer.name, &older.name),
        alias: local.alias.clone(),
        ignored: local.ignored || inc.ignored,
        open_ports: ports,
        ports_checked: checked,
        conflict: local.conflict,
    }
}

/// Fügt `new` Filter (nur unbekannte Namen) in den Text einer config.toml ein, ohne den Rest
/// (Kommentare, Reihenfolge) anzufassen. Ergebnis: neuer Text und Anzahl hinzugefügter Filter.
pub fn add_filters_to_toml(text: &str, new: &BTreeMap<String, String>) -> Result<(String, usize)> {
    let existing: toml::Table = toml::from_str(text).context("config.toml cannot be read")?;
    let have = existing.get("filters").and_then(|f| f.as_table());
    let lines: Vec<String> = new
        .iter()
        .filter(|(k, _)| have.is_none_or(|t| !t.contains_key(k.as_str())))
        .map(|(k, v)| format!("{} = {}", toml_string(k), toml_string(v)))
        .collect();
    if lines.is_empty() {
        return Ok((text.to_string(), 0));
    }
    let mut out: Vec<String> = text.lines().map(str::to_string).collect();
    match out.iter().position(|l| l.trim() == "[filters]") {
        Some(i) => out.splice(i + 1..i + 1, lines.iter().cloned()).for_each(drop),
        None => {
            if out.last().is_some_and(|l| !l.trim().is_empty()) {
                out.push(String::new());
            }
            out.push("[filters]".into());
            out.extend(lines.iter().cloned());
        }
    }
    let result = out.join("\n") + "\n";
    toml::from_str::<toml::Table>(&result).context("could not add the filters to config.toml")?;
    Ok((result, lines.len()))
}

/// TOML-Zeichenkette in "…" mit Escapes.
fn toml_string(s: &str) -> String {
    let mut q = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => q.push_str("\\\""),
            '\\' => q.push_str("\\\\"),
            c if c.is_control() => q.push_str(&format!("\\u{:04X}", c as u32)),
            c => q.push(c),
        }
    }
    q.push('"');
    q
}

#[cfg(test)]
mod tests {

    #[test]
    fn bad_ids_are_rejected_before_anything_is_written() {
        let mut b = Bundle { format: FORMAT, ..Default::default() };
        assert!(check(&b).is_ok());
        b.history.insert("../x".into(), vec![("scan-1.json".into(), Snapshot::default())]);
        assert!(check(&b).is_err());
        b.history.clear();
        b.history.insert("aa-bb".into(), vec![("../evil.json".into(), Snapshot::default())]);
        assert!(check(&b).is_err());
        b.history.clear();
        b.networks.push(NetworkStore { id: "a/b".into(), ..Default::default() });
        assert!(check(&b).is_err());
    }
    use super::*;
    use crate::expect::Expected;
    use std::net::Ipv4Addr;

    fn rec(first: &str, last: &str) -> Record {
        Record { first_seen: first.into(), last_seen: last.into(), ..Default::default() }
    }

    fn net(devices: &[(&str, Record)]) -> NetworkStore {
        NetworkStore {
            id: "gw-aa".into(),
            net: "192.168.1.0/24".into(),
            devices: devices.iter().map(|(k, r)| (k.to_string(), r.clone())).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn merge_keeps_earliest_first_seen_and_latest_last_seen() {
        let mut local = net(&[("k1", rec("2026-12-05 10:00", "2026-12-06 10:00"))]);
        let incoming = net(&[
            ("k1", rec("2026-12-01 10:00", "2026-12-09 10:00")),
            ("k2", rec("2026-12-02 10:00", "2026-12-02 10:00")),
        ]);
        let mut r = Report::default();
        merge_network(&mut local, &incoming, &mut r);
        assert_eq!(local.devices["k1"].first_seen, "2026-12-01 10:00");
        assert_eq!(local.devices["k1"].last_seen, "2026-12-09 10:00");
        assert!(local.devices.contains_key("k2"));
        assert_eq!((r.devices_added, r.devices_merged), (1, 1));
    }

    #[test]
    fn merge_does_not_overwrite_local_alias() {
        let mut local = net(&[("k1", Record { alias: Some("NAS".into()), ..rec("a", "b") })]);
        let incoming = net(&[("k1", Record { alias: Some("Backup".into()), ignored: true, ..rec("a", "b") })]);
        let mut r = Report::default();
        merge_network(&mut local, &incoming, &mut r);
        assert_eq!(local.devices["k1"].alias.as_deref(), Some("NAS"));
        assert!(local.devices["k1"].ignored, "ignoriert aus der Datei kommt dazu");
        assert_eq!(r.skipped.len(), 1, "{:?}", r.skipped);
    }

    #[test]
    fn merge_skips_alias_taken_by_other_device() {
        let mut local = net(&[("k1", Record { alias: Some("NAS".into()), ..rec("a", "b") }), ("k2", rec("a", "b"))]);
        let incoming = net(&[("k2", Record { alias: Some("nas".into()), ..rec("a", "b") })]);
        let mut r = Report::default();
        merge_network(&mut local, &incoming, &mut r);
        assert_eq!(local.devices["k2"].alias, None);
        assert_eq!(r.skipped.len(), 1);
    }

    #[test]
    fn merge_adds_expected_by_name() {
        let e = |name: &str| Expected {
            name: name.into(),
            ip: Ipv4Addr::new(192, 168, 1, 47),
            mac: None,
            note: String::new(),
            created: "x".into(),
            done: None,
        };
        let mut local = net(&[]);
        local.expected.push(e("HV-Server 3"));
        let mut incoming = net(&[]);
        incoming.expected = vec![e("hv-server 3"), e("HV-Server 4")];
        let mut r = Report::default();
        merge_network(&mut local, &incoming, &mut r);
        assert_eq!(local.expected.len(), 2);
        assert_eq!(r.expected_added, 1);
    }

    #[test]
    fn newer_format_is_rejected() {
        let err = parse(br#"{"format": 2}"#).unwrap_err().to_string();
        assert!(err.contains("newer netscan"), "{err}");
        assert!(parse(b"kein json").is_err());
    }

    #[test]
    fn roundtrip_build_parse() {
        let b = Bundle {
            format: FORMAT,
            created: "2026-12-10 09:00".into(),
            networks: vec![net(&[("k1", rec("a", "b"))])],
            filters: [("pis".to_string(), "vendor:raspberry".to_string())].into_iter().collect(),
            ..Default::default()
        };
        let back = parse(&serde_json::to_vec(&b).unwrap()).unwrap();
        assert_eq!(back.networks[0].devices["k1"], b.networks[0].devices["k1"]);
        assert_eq!(back.filters, b.filters);
    }

    #[test]
    fn filters_are_added_without_touching_the_rest() {
        let new: BTreeMap<String, String> =
            [("pis".to_string(), "vendor:x".to_string()), ("srv".to_string(), "name:hv-*".to_string())]
                .into_iter()
                .collect();
        let text = "# meine Einstellungen\n[filters]\npis = \"vendor:raspberry\" # Kommentar\n\n[history]\nkeep = 20\n";
        let (out, n) = add_filters_to_toml(text, &new).unwrap();
        assert_eq!(n, 1);
        assert!(out.contains("# meine Einstellungen") && out.contains("# Kommentar"), "{out}");
        let v: toml::Table = toml::from_str(&out).unwrap();
        assert_eq!(v["filters"]["pis"].as_str(), Some("vendor:raspberry"), "lokaler Filter bleibt");
        assert_eq!(v["filters"]["srv"].as_str(), Some("name:hv-*"));
        assert_eq!(v["history"]["keep"].as_integer(), Some(20));

        let (out, n) = add_filters_to_toml("", &new).unwrap();
        assert_eq!(n, 2);
        let v: toml::Table = toml::from_str(&out).unwrap();
        assert_eq!(v["filters"]["srv"].as_str(), Some("name:hv-*"));
    }

    #[test]
    fn odd_filter_names_are_quoted() {
        let new: BTreeMap<String, String> = [("a b\"".to_string(), "x\"y".to_string())].into_iter().collect();
        let (out, _) = add_filters_to_toml("", &new).unwrap();
        let v: toml::Table = toml::from_str(&out).unwrap();
        assert_eq!(v["filters"]["a b\""].as_str(), Some("x\"y"));
    }
}
