//! Die Unterbefehle.

use std::net::Ipv4Addr;

use anyhow::{Result, bail};
use common::netinfo::normalize_mac;

use crate::cli::{HistoryCmd, IgnoreCmd, NetCmd, ScanArgs};
use crate::history;
use crate::sanitize::clean;
use crate::scan;
use crate::store;
use crate::table::{self, Ignored};
use crate::ui::{self, style};

/// Scan mit Statuszeile auf stderr.
pub fn run_scan(opts: &scan::Options) -> Result<scan::Outcome> {
    ui::status("Scanning …");
    let mut found = 0usize;
    let res = scan::run(opts, |p| {
        match p {
            scan::Progress::Probe(common::protocol::ProbeEvent::Host(_)) => {
                found += 1;
                ui::status(&format!("Scanning … {found} found"));
            }
            scan::Progress::Names(n) => ui::status(&format!("Looking up names of {n} devices …")),
            _ => {}
        }
        std::ops::ControlFlow::Continue(())
    });
    ui::status("");
    let out = res?;
    if let Some(msg) = &out.migrated {
        let s = style();
        eprintln!("{}{msg}{}", s.yellow, s.reset);
    }
    Ok(out)
}

pub fn scan(args: &ScanArgs) -> Result<()> {
    let out = run_scan(&scan::Options { all: args.all, names: !args.no_names, ..Default::default() })?;
    let mode = if args.all { Ignored::Mark } else { Ignored::Hide };
    if let Some(path) = &args.csv {
        table::export_csv(&out.snapshot.devices, path)?;
    }
    if args.json {
        let mut snap = out.snapshot.clone();
        if mode == Ignored::Hide {
            snap.devices.retain(|d| !d.ignored);
        }
        println!("{}", serde_json::to_string_pretty(&snap)?);
    } else {
        println!("{}", table::render(&out.snapshot, mode));
        if out.first_scan {
            let s = style();
            println!("\n{}First scan of this network – from now on new devices are marked NEW.{}", s.dim, s.reset);
        }
    }
    Ok(())
}

/// Öffnet den Speicher des aktuellen Netzes; ohne bisherigen Scan → Fehler mit Hinweis.
fn current_store() -> Result<store::Locked> {
    let (id, _) = store::current_id()?;
    if !store::exists(&id) {
        bail!("No data for this network yet – run 'netscan scan' first.");
    }
    store::open(&id)
}

/// Sucht einen Eintrag per MAC oder IP und gibt seinen Schlüssel zurück.
fn find_key(st: &store::NetworkStore, target: &str) -> Option<String> {
    if let Some(mac) = normalize_mac(target) {
        return Some(mac);
    }
    let ip: Ipv4Addr = target.parse().ok()?;
    st.devices.iter().find(|(_, r)| r.ip == Some(ip)).map(|(k, _)| k.clone())
}

pub fn ignore(cmd: &IgnoreCmd) -> Result<()> {
    match cmd {
        IgnoreCmd::Add { all_current: true, targets } if !targets.is_empty() => {
            bail!("use either --all-current or IP/MAC addresses, not both")
        }
        IgnoreCmd::Add { all_current: true, .. } => {
            let out = run_scan(&scan::Options { all: true, ..Default::default() })?;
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
                    table::short_vendor(&clean(&r.vendor)),
                    clean(&r.name),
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
            let line = |d: &crate::device::Device| {
                format!(
                    "{:<15} {:<17} {:<30} {}",
                    d.ip.map(|i| i.to_string()).unwrap_or_else(|| "-".into()),
                    d.mac.as_deref().unwrap_or("-"),
                    table::short_vendor(&clean(&d.vendor)),
                    clean(&d.name)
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
            if diff.is_empty() {
                println!("No differences.");
            }
        }
    }
    Ok(())
}
