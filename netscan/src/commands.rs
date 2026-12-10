//! Die Unterbefehle.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::ops::ControlFlow;

use anyhow::{Result, bail};
use common::netinfo::normalize_mac;
use common::protocol::ProbeEvent;

use crate::cli::{AliasCmd, ExpectCmd, HistoryCmd, IgnoreCmd, NetCmd, ScanArgs};
use crate::device::{Device, sort_devices};
use crate::expect;
use crate::find;
use crate::history;
use crate::sanitize::clean;
use crate::scan;
use crate::store;
use crate::table::{self, Ignored};
use crate::ui::{self, style};
use crate::vendor::is_random_mac;
use crate::wol;

/// Scan mit Statuszeile auf stderr; `extra` sieht jeden Fortschritt und kann abbrechen.
pub fn run_scan_with(
    opts: &scan::Options,
    mut extra: impl FnMut(&scan::Progress) -> ControlFlow<()>,
) -> Result<scan::Outcome> {
    ui::status("Scanning …");
    let mut found = 0usize;
    let res = scan::run(opts, |p| {
        match &p {
            scan::Progress::Probe(ProbeEvent::Host(_)) => {
                found += 1;
                ui::status(&format!("Scanning … {found} found"));
            }
            scan::Progress::Names(n) => ui::status(&format!("Looking up names of {n} devices …")),
            _ => {}
        }
        extra(&p)
    });
    ui::status("");
    let out = res?;
    let s = style();
    if let Some(msg) = &out.migrated {
        eprintln!("{}{msg}{}", s.yellow, s.reset);
    }
    for c in &out.conflicts {
        eprintln!("{}warning: {} is used by {} devices: {}{}", s.red, c.ip, c.macs.len(), c.macs.join(", "), s.reset);
    }
    Ok(out)
}

pub fn scan(args: &ScanArgs) -> Result<()> {
    let f = find::load_filter(&args.filter)?;
    let opts = scan::Options {
        all: args.all,
        names: !args.no_names,
        range: args.range,
        skip_known: args.only_new,
        ..Default::default()
    };
    let out = run_scan_with(&opts, |_| ControlFlow::Continue(()))?;
    let mode = if args.all || f.wants_ignored() { Ignored::Mark } else { Ignored::Hide };
    let mut snap = out.snapshot.clone();
    if !f.is_empty() {
        snap.devices = find::matching(&out, &f, false);
    }
    sort_devices(&mut snap.devices, args.sort);
    if let Some(path) = &args.csv {
        table::export_csv(&snap.devices, path)?;
    }
    if args.json {
        if mode == Ignored::Hide {
            snap.devices.retain(|d| !d.ignored);
        }
        println!("{}", serde_json::to_string_pretty(&snap)?);
        return Ok(());
    }
    println!("{}", table::render(&snap, mode));
    let s = style();
    if !f.is_empty() {
        println!("{}Filter: {}{}", s.dim, clean(&f.source), s.reset);
    }
    if args.stats {
        println!("\n{}", stats(&out));
    }
    if out.first_scan {
        println!("\n{}First scan of this network – from now on new devices are marked NEW.{}", s.dim, s.reset);
    }
    Ok(())
}

/// Kurze Statistik für `scan --stats`.
fn stats(out: &scan::Outcome) -> String {
    let d = &out.snapshot.devices;
    let count = |f: &dyn Fn(&&Device) -> bool| d.iter().filter(f).count();
    let mut vendors: BTreeMap<String, usize> = BTreeMap::new();
    for dev in d.iter().filter(|x| !x.vendor.is_empty()) {
        *vendors.entry(table::short_vendor(&clean(&dev.vendor))).or_default() += 1;
    }
    let mut top: Vec<(String, usize)> = vendors.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let top: Vec<String> = top.iter().take(5).map(|(v, n)| format!("{v} {n}")).collect();
    let rtts: Vec<f32> = d.iter().filter_map(|x| x.rtt_ms).collect();
    let avg = if rtts.is_empty() { 0.0 } else { rtts.iter().sum::<f32>() / rtts.len() as f32 };
    let s = style();
    [
        format!("{}Statistics{}", s.bold, s.reset),
        format!(
            "  devices {} · new {} · ignored {} · known but offline {}",
            d.len(),
            count(&|x| x.new),
            count(&|x| x.ignored),
            out.offline.len()
        ),
        format!(
            "  with name {} · with IPv6 {} · IPv6 only {} · random MAC {}",
            count(&|x| !x.label().is_empty()),
            count(&|x| !x.ip6.is_empty()),
            count(&|x| x.ipv6_only()),
            count(&|x| x.mac.as_deref().is_some_and(is_random_mac))
        ),
        format!("  vendors: {}", if top.is_empty() { "-".to_string() } else { top.join(", ") }),
        format!("  average response {avg:.2} ms · scan took {:.1} s", out.duration.as_secs_f32()),
    ]
    .join("\n")
}

/// Unterschiede zweier Scans ausgeben (Verlauf und `watch`).
pub fn print_diff(diff: &history::Diff) {
    let s = style();
    let line = |d: &Device| {
        format!(
            "{:<15} {:<17} {:<30} {}",
            d.ip.map(|i| i.to_string()).unwrap_or_else(|| "-".into()),
            d.mac.as_deref().unwrap_or("-"),
            table::short_vendor(&clean(&d.vendor)),
            clean(d.label())
        )
    };
    for d in &diff.added {
        println!("{}+ new      {}{}", s.green, line(d), s.reset);
    }
    for d in &diff.gone {
        println!("{}- gone     {}{}", s.red, line(d), s.reset);
    }
    for m in &diff.moved {
        let before = m.before.ip.map(|i| i.to_string()).unwrap_or_else(|| "-".into());
        println!("{}~ new IP   {before} → {}{}", s.yellow, line(&m.after), s.reset);
    }
}

/// Öffnet den Speicher des aktuellen Netzes; ohne bisherigen Scan → Fehler mit Hinweis.
fn current_store() -> Result<store::Locked> {
    let (id, _) = store::current_id()?;
    if !store::exists(&id) {
        bail!("No data for this network yet – run 'netscan scan' first.");
    }
    store::open(&id)
}

/// Sucht einen Eintrag per MAC, IP oder Alias und gibt seinen Schlüssel zurück.
/// Schlüssel eines bekannten Geräts aus MAC, IP oder eigenem Namen (Alias).
pub fn find_key(st: &store::NetworkStore, target: &str) -> Option<String> {
    if let Some(mac) = normalize_mac(target) {
        return Some(mac);
    }
    if let Ok(ip) = target.parse::<Ipv4Addr>() {
        // Neuester Eintrag zuerst: eine IP kann früher einem anderen Gerät gehört haben.
        return st
            .devices
            .iter()
            .filter(|(_, r)| r.ip == Some(ip))
            .max_by(|a, b| a.1.last_seen.cmp(&b.1.last_seen))
            .map(|(k, _)| k.clone());
    }
    let low = target.to_lowercase();
    st.devices.iter().find(|(_, r)| r.alias.as_deref().is_some_and(|a| a.to_lowercase() == low)).map(|(k, _)| k.clone())
}

pub fn alias(cmd: &AliasCmd) -> Result<()> {
    match cmd {
        AliasCmd::Set { target, name } => {
            let mut st = current_store()?;
            let name = clean(name.trim());
            if name.is_empty() {
                bail!("the name must not be empty (remove a name with: netscan alias rm {target})");
            }
            // Ziel: MAC, IP oder bisheriger Alias (find_key kennt alle drei).
            let Some(key) = find_key(&st.data, target) else {
                bail!(
                    "{target} is unknown on this network (no MAC, no scanned IP, no own name) – run 'netscan scan' \
                     first or use the MAC address"
                );
            };
            let rec = st.data.devices.entry(key.clone()).or_insert_with(|| store::Record {
                first_seen: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
                ..Default::default()
            });
            rec.alias = Some(name.clone());
            st.save()?;
            println!("{key} is now called: {name}");
        }
        AliasCmd::Rm { target } => {
            let mut st = current_store()?;
            match find_key(&st.data, target).and_then(|k| st.data.devices.get_mut(&k)) {
                Some(r) if r.alias.is_some() => {
                    r.alias = None;
                    st.save()?;
                    println!("Own name of {target} removed.");
                }
                _ => bail!("{target} has no own name."),
            }
        }
        AliasCmd::List => {
            let st = current_store()?;
            let s = style();
            let mut list: Vec<(&String, &store::Record)> =
                st.data.devices.iter().filter(|(_, r)| r.alias.is_some()).collect();
            if list.is_empty() {
                println!(
                    "No own names in {} yet. Set one with: netscan alias set IP|MAC NAME",
                    clean(&st.data.display_name())
                );
                return Ok(());
            }
            list.sort_by_key(|(_, r)| r.alias.clone().unwrap_or_default().to_lowercase());
            println!("{}{:<24} {:<15} {:<17} {:<24} name{}", s.bold, "Alias", "IP", "MAC", "Vendor", s.reset);
            for (k, r) in list {
                let mac = if normalize_mac(k).is_some() { k.as_str() } else { "-" };
                println!(
                    "{:<24} {:<15} {mac:<17} {:<24} {}",
                    table::cut(&clean(r.alias.as_deref().unwrap_or_default()), 24),
                    r.ip.map(|i| i.to_string()).unwrap_or_else(|| "-".into()),
                    table::cut(&table::short_vendor(&clean(&r.vendor)), 24),
                    clean(&r.name)
                );
            }
        }
    }
    Ok(())
}

/// `netscan wol`: Ziel als MAC, sonst per IP/Alias im aktuellen oder einem anderen bekannten Netz.
pub fn wol(target: &str) -> Result<()> {
    let mac = match normalize_mac(target) {
        Some(m) => m,
        None => {
            let mut nets = store::load_all()?;
            if let Ok((id, _)) = store::current_id() {
                nets.sort_by_key(|n| n.id != id); // aktuelles Netz zuerst
            }
            nets.iter().find_map(|n| find_key(n, target).filter(|k| normalize_mac(k).is_some())).ok_or_else(|| {
                anyhow::anyhow!("{target} is unknown – give the MAC address (e.g. netscan wol b8:27:eb:12:34:56)")
            })?
        }
    };
    let targets = wol::send(&mac)?;
    println!("Magic packet for {mac} sent to {}.", targets.join(", "));
    println!(
        "{}The device wakes up only if Wake-on-LAN is enabled in its BIOS/settings.{}",
        style().dim,
        style().reset
    );
    Ok(())
}

pub fn ignore(cmd: &IgnoreCmd) -> Result<()> {
    match cmd {
        IgnoreCmd::Add { all_current: true, targets } if !targets.is_empty() => {
            bail!("use either --all-current or IP/MAC addresses, not both")
        }
        IgnoreCmd::Add { all_current: true, .. } => {
            let out = run_scan_with(&scan::Options { all: true, ..Default::default() }, |_| ControlFlow::Continue(()))?;
            let mut st = store::open(&out.snapshot.network_id)?;
            let mut added = 0;
            for d in &out.snapshot.devices {
                if let Some(r) = st.data.devices.get_mut(&d.ident())
                    && !r.ignored
                {
                    r.ignored = true;
                    added += 1;
                }
            }
            st.save()?;
            println!("{}", table::render(&out.snapshot, Ignored::Mark));
            println!(
                "\n{added} device(s) added – {} on the ignore list of {}. Ignored addresses are {}.",
                st.data.ignored_count(),
                clean(&st.data.display_name()),
                if st.data.skip { "NOT scanned anymore" } else { "still scanned, but hidden" }
            );
        }
        IgnoreCmd::Add { targets, .. } => {
            if targets.is_empty() {
                bail!("name IP or MAC addresses, or use --all-current");
            }
            let mut st = current_store()?;
            for t in targets {
                let Some(key) = find_key(&st.data, t) else {
                    bail!("{t} is unknown on this network (not a MAC, and no scanned device has this IP)");
                };
                let rec = st.data.devices.entry(key).or_insert_with(|| store::Record {
                    first_seen: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
                    ..Default::default()
                });
                rec.ignored = true;
            }
            st.save()?;
            println!("{} device(s) on the ignore list.", st.data.ignored_count());
        }
        IgnoreCmd::Rm { target } => {
            let mut st = current_store()?;
            match find_key(&st.data, target).and_then(|k| st.data.devices.get_mut(&k)) {
                Some(r) if r.ignored => {
                    r.ignored = false;
                    st.save()?;
                    println!("{target} removed from the ignore list.");
                }
                _ => bail!("{target} is not on the ignore list."),
            }
        }
        IgnoreCmd::Clear => {
            let mut st = current_store()?;
            let n = st.data.ignored_count();
            st.data.devices.values_mut().for_each(|r| r.ignored = false);
            st.data.skip = false;
            st.save()?;
            println!("Ignore list cleared ({n} devices), skip mode off.");
        }
        IgnoreCmd::List => {
            let st = current_store()?;
            let s = style();
            let mut list: Vec<(&String, &store::Record)> = st.data.devices.iter().filter(|(_, r)| r.ignored).collect();
            if list.is_empty() {
                println!("No devices on the ignore list of {}.", clean(&st.data.display_name()));
                return Ok(());
            }
            list.sort_by_key(|(k, r)| (r.ip.is_none(), r.ip, (*k).clone()));
            println!(
                "{}Ignore list of {}{} · {} devices · ignored addresses are {}",
                s.bold,
                clean(&st.data.display_name()),
                s.reset,
                list.len(),
                if st.data.skip { "NOT scanned" } else { "scanned, but hidden" }
            );
            println!("{}{:<15} {:<17} {:<24} {:<24} first seen{}", s.bold, "IP", "MAC", "Vendor", "Name", s.reset);
            for (k, r) in list {
                let mac = if normalize_mac(k).is_some() { k.as_str() } else { "-" };
                let ip = r.ip.map(|i| i.to_string()).unwrap_or_else(|| "-".into());
                println!(
                    "{ip:<15} {mac:<17} {:<24} {:<24} {}",
                    table::cut(&table::short_vendor(&clean(&r.vendor)), 24),
                    table::cut(&clean(r.alias.as_deref().unwrap_or(&r.name)), 24),
                    r.first_seen
                );
            }
            if st.data.skip {
                println!(
                    "{}Note: if DHCP gives an ignored address to a new device, that device will not be found. \
                     Scan everything again: netscan ignore skip off{}",
                    s.dim, s.reset
                );
            }
        }
        IgnoreCmd::Skip { mode } => {
            let mut st = current_store()?;
            st.data.skip = mode == "on";
            st.save()?;
            println!(
                "Ignored addresses are {}.",
                if st.data.skip { "no longer scanned" } else { "scanned again (but still hidden)" }
            );
        }
    }
    Ok(())
}

pub fn net(cmd: &NetCmd) -> Result<()> {
    match cmd {
        NetCmd::List => {
            let current = store::current_id().ok().map(|(id, _)| id);
            let all = store::load_all()?;
            if all.is_empty() {
                println!("No networks scanned yet.");
                return Ok(());
            }
            let s = style();
            println!(
                "{}  {:<26} {:<18} {:>7} {:>8}  last scan{}",
                s.bold, "Name", "Subnet", "devices", "ignored", s.reset
            );
            for n in all {
                let mark = if current.as_deref() == Some(n.id.as_str()) { "*" } else { " " };
                println!(
                    "{mark} {:<26} {:<18} {:>7} {:>8}  {}",
                    clean(&n.display_name()),
                    n.net,
                    n.devices.len(),
                    n.ignored_count(),
                    n.last_scan
                );
            }
            println!("{}* = current network{}", s.dim, s.reset);
        }
        NetCmd::Rename { name } => {
            let mut st = current_store()?;
            let name = clean(name.trim());
            st.data.label = (!name.is_empty()).then_some(name);
            st.save()?;
            println!("Current network is now called: {}", st.data.display_name());
        }
    }
    Ok(())
}

pub fn history(cmd: Option<&HistoryCmd>) -> Result<()> {
    let (id, _) = store::current_id()?;
    let scans = history::list(&id)?;
    let s = style();
    if scans.is_empty() {
        println!("No saved scans for this network yet.");
        return Ok(());
    }
    let get = |n: u32| -> Result<&history::Snapshot> {
        match scans.get(n as usize - 1) {
            Some((_, snap)) => Ok(snap),
            None => bail!("There are only {} saved scans.", scans.len()),
        }
    };
    match cmd {
        None | Some(HistoryCmd::List) => {
            println!("{}Saved scans of {}{}", s.bold, clean(&scans[0].1.label), s.reset);
            for (i, (_, snap)) in scans.iter().enumerate() {
                println!(
                    "  {}  {}  {:>3} devices   view: netscan history show {}",
                    i + 1,
                    snap.time,
                    snap.devices.len(),
                    i + 1
                );
            }
            println!("Differences between the last two: netscan history compare");
        }
        Some(HistoryCmd::Show { n }) => println!("{}", table::render(get(*n)?, Ignored::Mark)),
        Some(HistoryCmd::Compare { older, newer }) => {
            let (old, new) = (get(*older)?, get(*newer)?);
            println!("{}Comparing {} → {}{}", s.bold, old.time, new.time, s.reset);
            let diff = history::compare(&old.devices, &new.devices);
            print_diff(&diff);
            if diff.is_empty() {
                println!("No differences.");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_key_accepts_mac_ip_and_alias() {
        let mut st = store::NetworkStore::default();
        st.devices.insert(
            "b8:27:eb:00:00:20".into(),
            store::Record {
                ip: Some(Ipv4Addr::new(192, 168, 1, 20)),
                alias: Some("Drucker Flur".into()),
                ..Default::default()
            },
        );
        let key = Some("b8:27:eb:00:00:20".to_string());
        assert_eq!(find_key(&st, "B8-27-EB-00-00-20"), key);
        assert_eq!(find_key(&st, "192.168.1.20"), key);
        assert_eq!(find_key(&st, "drucker flur"), key, "Alias, Groß-/Kleinschreibung egal");
        assert_eq!(find_key(&st, "Keller"), None);
    }
}

/// Eine Zeile der Ausgabe von `expect check`/`list`.
fn expect_line(e: &expect::Expected, status: &expect::Status, st: &store::NetworkStore) -> String {
    let s = style();
    let who = |key: &str| {
        let r = st.devices.get(key);
        let label = r
            .and_then(|r| r.alias.clone().filter(|a| !a.eq_ignore_ascii_case(&e.name)))
            .or_else(|| r.map(|r| r.name.clone()).filter(|n| !n.is_empty()))
            .unwrap_or_else(|| key.to_string());
        let vendor = r.map(|r| table::short_vendor(&r.vendor)).filter(|v| !v.is_empty());
        match vendor {
            Some(v) => format!("{label} ({key}, {v})"),
            None => format!("{label} ({key})"),
        }
    };
    let head = format!("{}  {}", e.name, e.ip);
    match status {
        expect::Status::Ok { key } => format!("{}✓ {head}{}  ok – {}", s.green, s.reset, who(key)),
        expect::Status::Elsewhere { key, ip } => format!(
            "{}↔ {head}{}  not there, but a new device is at {ip} – check the note? {}",
            s.yellow,
            s.reset,
            who(key)
        ),
        expect::Status::Taken { key } => {
            format!("{}✗ {head}{}  the address is already used by {}", s.red, s.reset, who(key))
        }
        expect::Status::Conflict => {
            format!("{}! {head}{}  IP conflict: several devices answer on this address", s.red, s.reset)
        }
        expect::Status::Missing => format!("{}– {head}{}  nothing found yet", s.dim, s.reset),
    }
}

#[derive(serde::Serialize)]
struct ExpectReport<'a> {
    #[serde(flatten)]
    entry: &'a expect::Expected,
    #[serde(flatten)]
    status: &'a expect::Status,
}

fn print_expected(rows: &[(expect::Expected, expect::Status)], st: &store::NetworkStore, json: bool) -> Result<()> {
    if json {
        let list: Vec<ExpectReport> = rows.iter().map(|(entry, status)| ExpectReport { entry, status }).collect();
        println!("{}", serde_json::to_string_pretty(&list)?);
    } else if rows.is_empty() {
        println!("Nothing expected. Add an entry with: netscan expect add NAME IP");
    } else {
        for (e, status) in rows {
            println!("{}", expect_line(e, status, st));
        }
    }
    Ok(())
}

/// Wertet alle (bzw. die genannten) Einträge aus und bestätigt die passenden.
fn evaluate_expected(
    st: &mut store::NetworkStore,
    names: &[String],
    conflicts: &[crate::conflict::Conflict],
    own_key: Option<&str>,
    now: &str,
) -> Vec<(expect::Expected, expect::Status)> {
    let rows: Vec<(expect::Expected, expect::Status)> = st
        .expected
        .iter()
        .filter(|e| names.is_empty() || names.iter().any(|n| n.eq_ignore_ascii_case(&e.name)))
        .map(|e| (e.clone(), expect::evaluate(e, &st.devices, &st.last_scan, conflicts, own_key, st.gateway)))
        .collect();
    for (e, status) in &rows {
        if let expect::Status::Ok { key } = status {
            expect::apply_ok(st, &e.name, key, now);
        }
    }
    rows
}

pub fn expect(cmd: &ExpectCmd) -> Result<bool> {
    let now = || chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    match cmd {
        ExpectCmd::Add { name, ip, mac, note } => {
            let (id, cur) = store::current_id()?;
            let mut st = store::open(&id)?;
            if st.data.net.is_empty() {
                st.data.net = cur.net.to_string();
            }
            expect::add(&mut st.data, name, *ip, mac.as_deref(), note, &now())?;
            st.save()?;
            println!("Expecting {} at {ip}. Check with: netscan expect check (--wait to keep scanning)", name.trim());
            Ok(true)
        }
        ExpectCmd::List { json } => {
            let st = current_store()?;
            let own = own_key();
            let mut data = st.data.clone();
            let rows = evaluate_expected(&mut data, &[], &[], own.as_deref(), &now());
            print_expected(&rows, &data, *json)?;
            Ok(true)
        }
        ExpectCmd::Rm { name } => {
            let mut st = current_store()?;
            if !expect::remove(&mut st.data, name) {
                bail!("'{name}' is not expected (see: netscan expect list)");
            }
            st.save()?;
            println!("Removed {name}.");
            Ok(true)
        }
        ExpectCmd::Clear => {
            let mut st = current_store()?;
            let n = st.data.expected.len();
            st.data.expected.clear();
            st.save()?;
            println!("Removed {n} entries.");
            Ok(true)
        }
        ExpectCmd::Check { names, wait, timeout, interval, json } => {
            {
                let st = current_store_or_empty()?;
                for n in names {
                    if !st.data.expected.iter().any(|e| e.name.eq_ignore_ascii_case(n)) {
                        bail!("'{n}' is not expected (see: netscan expect list)");
                    }
                }
                if st.data.expected.is_empty() {
                    bail!("nothing is expected yet – add an entry with: netscan expect add NAME IP");
                }
            }
            let deadline = timeout.map(|t| std::time::Instant::now() + t);
            loop {
                let out = run_scan_with(&scan::Options::default(), |_| ControlFlow::Continue(()))?;
                let own = out.snapshot.devices.iter().find(|d| d.own).map(Device::ident);
                let mut st = current_store()?;
                let rows = evaluate_expected(&mut st.data, names, &out.conflicts, own.as_deref(), &now());
                st.save()?;
                let missing = rows.iter().any(|(_, s)| *s == expect::Status::Missing);
                let timed_out = deadline.is_some_and(|d| std::time::Instant::now() >= d);
                if !*wait || !missing || timed_out {
                    print_expected(&rows, &st.data, *json)?;
                    return Ok(rows.iter().all(|(_, s)| s.is_ok()));
                }
                let found = rows.len() - rows.iter().filter(|(_, s)| *s == expect::Status::Missing).count();
                drop(st);
                let until = std::time::Instant::now() + std::time::Duration::from_secs(*interval);
                while std::time::Instant::now() < until {
                    let left = until.saturating_duration_since(std::time::Instant::now()).as_secs() + 1;
                    ui::status(&format!("{found}/{} found – scanning again in {left} s (Ctrl+C to stop)", rows.len()));
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
                ui::status("");
            }
        }
    }
}

/// Speicher des aktuellen Netzes; gibt es ihn noch nicht, ein leerer (nicht gespeicherter).
fn current_store_or_empty() -> Result<store::Locked> {
    let (id, _) = store::current_id()?;
    store::open(&id)
}

/// Schlüssel des eigenen Rechners (seine MAC), soweit ermittelbar.
fn own_key() -> Option<String> {
    let cur = common::netinfo::detect().ok()?;
    common::netinfo::mac_of(&cur.dev).and_then(|m| normalize_mac(&m))
}

/// `netscan free`.
pub fn free(all: bool, json: bool) -> Result<()> {
    let st = current_store()?;
    let net: common::Net4 = st.data.net.parse().map_err(|e| anyhow::anyhow!("network {}: {e}", st.data.net))?;
    let own = common::netinfo::detect().map(|c| c.ip).map_err(anyhow::Error::msg)?;
    if st.data.last_scan.is_empty() {
        bail!("no complete scan of this network yet – run 'netscan scan' first");
    }
    let list = crate::free::free(&net, &st.data.devices, &st.data.last_scan, own, st.data.gateway, all);
    if json {
        println!("{}", serde_json::to_string_pretty(&list)?);
        return Ok(());
    }
    let s = style();
    let never: Vec<String> = list.iter().filter(|f| f.last_seen.is_none()).map(|f| f.ip.to_string()).collect();
    println!("{}Free in {net}{} (last scan {}): {} never used", s.bold, s.reset, st.data.last_scan, never.len());
    println!("{}", compress_ips(&list.iter().filter(|f| f.last_seen.is_none()).map(|f| f.ip).collect::<Vec<_>>()));
    if all {
        let offline: Vec<_> = list.iter().filter(|f| f.last_seen.is_some()).collect();
        if !offline.is_empty() {
            println!("{}Used before, offline now{}", s.bold, s.reset);
            for f in offline {
                println!("  {:<15}  last seen {}", f.ip, f.last_seen.as_deref().unwrap_or_default());
            }
        }
    }
    Ok(())
}

/// `[.5, .6, .7, .9]` → `192.168.1.5-7, 192.168.1.9` (zusammenhängende Bereiche).
pub fn compress_ips(ips: &[Ipv4Addr]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < ips.len() {
        let start = ips[i];
        let mut end = start;
        while i + 1 < ips.len() && u32::from(ips[i + 1]) == u32::from(end) + 1 {
            i += 1;
            end = ips[i];
        }
        parts.push(if start == end { start.to_string() } else { format!("{start}-{}", end.octets()[3]) });
        i += 1;
    }
    if parts.is_empty() { "  (none)".into() } else { format!("  {}", parts.join(", ")) }
}

/// `netscan test`: erreichbar? Antwortzeit, MAC/Hersteller, offene Ports aller Kategorien.
pub fn test(target: &str) -> Result<bool> {
    let (id, key, ip) = crate::ports::resolve(target)?;
    let opts = scan::Options { range: Some((ip, ip)), names: true, history: false, ..Default::default() };
    let out = run_scan_with(&opts, |_| ControlFlow::Continue(()))?;
    let s = style();
    let dev = out.snapshot.devices.iter().find(|d| d.ip == Some(ip) && !d.own);
    let key = key.or_else(|| dev.map(Device::ident));
    match dev {
        Some(d) => {
            let rtt = d.rtt_ms.map(|r| format!("{r:.1} ms")).unwrap_or_else(|| "?".into());
            println!("{}✓ {ip} answers{} ({rtt})", s.green, s.reset);
            println!("  MAC     {}  {}", d.mac.as_deref().unwrap_or("-"), table::short_vendor(&d.vendor));
            if !d.label().is_empty() {
                println!("  name    {}", d.label());
            }
            if d.conflict {
                println!("{}  ! IP conflict: another device answers on {ip} too{}", s.red, s.reset);
            }
        }
        None => println!("{}✗ {ip} does not answer{} (no ARP reply)", s.red, s.reset),
    }
    let cats = crate::ports::categories()?;
    let ports = crate::ports::select(&cats, &[], None)?;
    let open = crate::ports::check_and_remember(&id, key.as_deref(), ip, &ports)?;
    if open.is_empty() {
        println!("  ports   none of {} open", ports.len());
    } else {
        let list: Vec<String> = open.iter().map(|p| format!("{p} {}", crate::ports::service(*p))).collect();
        println!("  ports   {}", list.join(", "));
    }
    Ok(dev.is_some())
}

#[cfg(test)]
mod free_tests {
    use super::*;

    #[test]
    fn ranges_are_compressed() {
        let ip = |n| Ipv4Addr::new(192, 168, 1, n);
        assert_eq!(compress_ips(&[ip(5), ip(6), ip(7), ip(9)]), "  192.168.1.5-7, 192.168.1.9");
        assert_eq!(compress_ips(&[]), "  (none)");
    }
}

/// `netscan export`.
pub fn export(output: Option<&std::path::Path>, history: bool, network: Option<&str>) -> Result<()> {
    let b = crate::export::build(history, network)?;
    let default = format!("netscan-export-{}.json", chrono::Local::now().format("%Y-%m-%d"));
    let path = output.map(std::path::Path::to_path_buf).unwrap_or_else(|| default.into());
    std::fs::write(&path, serde_json::to_vec_pretty(&b)?)
        .map_err(|e| anyhow::anyhow!("cannot write {}: {e}", path.display()))?;
    let devices: usize = b.networks.iter().map(|n| n.devices.len()).sum();
    let snaps: usize = b.history.values().map(Vec::len).sum();
    println!(
        "Saved {} networks, {devices} devices, {} filters, {} port categories{} to {}",
        b.networks.len(),
        b.filters.len(),
        b.port_categories.len(),
        if history { format!(", {snaps} saved scans") } else { String::new() },
        path.display()
    );
    Ok(())
}

/// `netscan import`.
pub fn import(file: &std::path::Path, dry_run: bool) -> Result<()> {
    let bytes = std::fs::read(file).map_err(|e| anyhow::anyhow!("cannot read {}: {e}", file.display()))?;
    let b = crate::export::parse(&bytes)?;
    let r = crate::export::import(&b, dry_run)?;
    let s = style();
    println!(
        "{}{}{}{} networks new · devices {} new, {} merged · {} expected · {} filters · {} port categories · {} saved scans",
        s.bold,
        if dry_run { "Would import: " } else { "Imported: " },
        s.reset,
        r.networks_added,
        r.devices_added,
        r.devices_merged,
        r.expected_added,
        r.filters_added,
        r.categories_added,
        r.snapshots_added,
    );
    for line in &r.skipped {
        println!("{}  kept local: {line}{}", s.yellow, s.reset);
    }
    Ok(())
}
