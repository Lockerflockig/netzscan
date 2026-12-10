//! `netscan find` und `netscan watch`.

use std::collections::{BTreeMap, HashMap};
use std::io::IsTerminal;
use std::ops::ControlFlow;
use std::time::{Duration, Instant};

use anyhow::Result;
use common::protocol::ProbeEvent;

use crate::cli::{FindArgs, WatchArgs};
use crate::commands::{print_diff, run_scan_with};
use crate::device::Device;
use crate::filter::Filter;
use crate::history::{self, Snapshot};
use crate::sanitize::clean;
use crate::scan::{self, Outcome, Progress};
use crate::table::{self, Ignored};
use crate::ui::{self, style};
use crate::vendor::Vendors;
use crate::{config, filter};

/// Filter aus den Argumenten (mit gespeicherten Filtern `@name`).
pub fn load_filter(args: &[String]) -> Result<Filter> {
    let cfg = config::load()?;
    Ok(Filter::parse(&config::expand(args, &cfg)?)?)
}

/// Alle Geräte eines Scans, die zum Filter passen (bei Bedarf auch bekannte, gerade fehlende).
pub fn matching(out: &Outcome, f: &Filter, hide_ignored: bool) -> Vec<Device> {
    let mut v: Vec<Device> =
        out.snapshot.devices.iter().chain(if f.wants_offline() { &out.offline[..] } else { &[] }).cloned().collect();
    v.retain(|d| is_hit(d, f, hide_ignored));
    v
}

/// Passt das Gerät und wird es gezeigt? (Für die Vorschau während des Scans und das Endergebnis gleich.)
fn is_hit(d: &Device, f: &Filter, hide_ignored: bool) -> bool {
    f.matches(d) && !(hide_ignored && d.ignored && !f.wants_ignored())
}

fn search_once(f: &Filter, args: &FindArgs, limit: Option<usize>) -> Result<(Vec<Device>, Outcome)> {
    let early_stop = limit.filter(|_| f.allows_early_stop());
    let vendors = if early_stop.is_some() { Vendors::load_system() } else { Vendors::default() };
    let (known, first) = if early_stop.is_some() { scan::known_devices() } else { (BTreeMap::new(), true) };
    let mut hits = 0usize;
    let mut gateway = None;
    // MACs in der Reihenfolge der Antworten: „erster Treffer“ = Gerät, das zuerst geantwortet hat.
    let mut answered: Vec<String> = Vec::new();
    let opts = scan::Options {
        all: !args.respect_ignore,
        names: f.needs_names(),
        update_store: false,
        history: false,
        ..Default::default()
    };
    let out = run_scan_with(&opts, |p| {
        match p {
            Progress::Probe(ProbeEvent::Net(info)) => gateway = info.gateway,
            Progress::Probe(ProbeEvent::Host(h)) => {
                answered.push(h.mac.clone());
                if let Some(n) = early_stop
                    && is_hit(&scan::preview(h, &vendors, &known, first, gateway), f, args.respect_ignore)
                {
                    hits += 1;
                    if hits >= n {
                        return ControlFlow::Break(());
                    }
                }
            }
            _ => {}
        }
        ControlFlow::Continue(())
    })?;
    let mut found = matching(&out, f, args.respect_ignore);
    if let Some(n) = limit {
        by_answer_order(&mut found, &answered);
        found.truncate(n);
    }
    Ok((found, out))
}

/// Sortiert Geräte nach der Reihenfolge ihrer ARP-Antworten. Geräte ohne Antwort (der eigene
/// Rechner, nur per IPv6 gefunden, offline) kommen danach, in ihrer bisherigen Reihenfolge.
fn by_answer_order(devices: &mut [Device], answered: &[String]) {
    let pos: HashMap<&str, usize> = answered.iter().enumerate().map(|(i, m)| (m.as_str(), i)).rev().collect();
    devices.sort_by_key(|d| d.mac.as_deref().and_then(|m| pos.get(m).copied()).unwrap_or(usize::MAX));
}

/// Ein Feld für `--format`.
fn field(d: &Device, name: &str) -> Option<String> {
    let note = || {
        let mut n = Vec::new();
        for (on, text) in [
            (d.own, "this device"),
            (d.gateway, "router/gateway"),
            (d.new, "NEW"),
            (d.ipv6_only(), "IPv6 only"),
            (d.offline, "offline"),
            (d.ignored, "ignored"),
        ] {
            if on {
                n.push(text);
            }
        }
        n.join(", ")
    };
    Some(match name {
        "ip" => d.ip.map(|i| i.to_string()).unwrap_or_default(),
        "ip6" => d.best_ip6().map(|i| i.to_string()).unwrap_or_default(),
        "mac" => d.mac.clone().unwrap_or_default(),
        "vendor" => d.vendor.clone(),
        "name" => d.name.clone(),
        "alias" => d.alias.clone(),
        "label" => d.label().to_string(),
        "ms" => d.rtt_ms.map(|m| format!("{m:.2}")).unwrap_or_default(),
        "first_seen" => d.first_seen.clone(),
        "note" => note(),
        _ => return None,
    })
}

/// Füllt eine Vorlage wie `"{ip}\t{name}"`. Unbekannte Felder bleiben stehen; `\t` und `\n` werden übersetzt.
pub fn render_template(tpl: &str, d: &Device) -> String {
    let tpl = tpl.replace("\\t", "\t").replace("\\n", "\n");
    let mut out = String::new();
    let mut rest = tpl.as_str();
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('}').and_then(|end| field(d, &after[..end]).map(|v| (end, v))) {
            Some((end, v)) => {
                out.push_str(&clean(&v));
                rest = &after[end + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn print_found(found: &[Device], out: &Outcome, args: &FindArgs, f: &Filter) -> Result<()> {
    if args.json {
        println!("{}", serde_json::to_string_pretty(found)?);
    } else if args.ip_only {
        for d in found {
            if let Some(ip) = d.ip.map(|i| i.to_string()).or_else(|| d.best_ip6().map(|i| i.to_string())) {
                println!("{ip}");
            }
        }
    } else if let Some(tpl) = &args.format {
        for d in found {
            println!("{}", render_template(tpl, d));
        }
    } else {
        let snap = Snapshot { devices: found.to_vec(), ..out.snapshot.clone() };
        println!("{}", table::render(&snap, Ignored::Mark));
        let s = style();
        if !out.complete {
            println!("{}Stopped after the first match – the rest of the network was not scanned.{}", s.dim, s.reset);
        }
        if f.needs_names() {
            println!("{}Names were looked up for this search.{}", s.dim, s.reset);
        }
    }
    Ok(())
}

/// `netscan find`. Ergebnis: `true` = gefunden (bzw. bei `--wait-gone`: verschwunden).
pub fn find(args: &FindArgs) -> Result<bool> {
    let f = load_filter(&args.filter)?;
    if f.is_empty() {
        return Err(filter::UsageError("find needs a filter, e.g. netscan find vendor:raspberry".into()).into());
    }
    let limit = if args.first { Some(1) } else { args.count.map(|n| n as usize) };
    let started = Instant::now();
    let s = style();
    let mut round = 0u32;
    loop {
        round += 1;
        let (found, out) = search_once(&f, args, limit)?;
        let done = if args.wait_gone { found.is_empty() } else { !found.is_empty() };
        if done {
            if args.wait_gone {
                eprintln!("No device matches '{}' anymore.", clean(&f.source));
            } else {
                print_found(&found, &out, args, &f)?;
            }
            return Ok(true);
        }
        if !args.wait && !args.wait_gone {
            eprintln!("{}No device matches '{}'.{}", s.yellow, clean(&f.source), s.reset);
            return Ok(false);
        }
        if let Some(t) = args.timeout.filter(|t| started.elapsed() + Duration::from_secs(args.interval) > *t) {
            eprintln!(
                "{}Timeout ({} s) reached: {}{}",
                s.yellow,
                t.as_secs(),
                if args.wait { "no device matched." } else { "matching devices are still there." },
                s.reset
            );
            return Ok(false);
        }
        let what = if args.wait { "No match yet" } else { "Still there" };
        let wait_until = Instant::now() + Duration::from_secs(args.interval);
        while Instant::now() < wait_until {
            let left = wait_until.saturating_duration_since(Instant::now()).as_secs() + 1;
            ui::status(&format!("{what} (round {round}) – next scan in {left} s · Ctrl+C to stop"));
            std::thread::sleep(Duration::from_millis(500).min(wait_until.saturating_duration_since(Instant::now())));
        }
        ui::status("");
    }
}

/// `netscan watch`: wiederholt scannen, Tabelle und Änderungen zeigen.
pub fn watch(args: &WatchArgs) -> Result<()> {
    let f = load_filter(&args.filter)?;
    let s = style();
    let term = std::io::stdout().is_terminal();
    let mut prev: Option<Vec<Device>> = None;
    loop {
        let opts = scan::Options { names: !args.no_names, history: false, ..Default::default() };
        match run_scan_with(&opts, |_| ControlFlow::Continue(())) {
            Ok(out) => {
                let shown = matching(&out, &f, true);
                if term {
                    print!("\x1b[H\x1b[2J");
                }
                let snap = Snapshot { devices: shown.clone(), ..out.snapshot.clone() };
                println!("{}", table::render(&snap, Ignored::Hide));
                if !f.is_empty() {
                    println!("{}Filter: {}{}", s.dim, clean(&f.source), s.reset);
                }
                if let Some(p) = &prev {
                    let diff = history::compare(p, &shown);
                    if !diff.is_empty() {
                        println!("\n{}Changes since the last scan:{}", s.bold, s.reset);
                        print_diff(&diff);
                    }
                }
                prev = Some(shown);
            }
            Err(e) => eprintln!("{}{e:#}{}", s.red, s.reset),
        }
        println!("{}Next scan in {} s · Ctrl+C to stop{}", s.dim, args.interval, s.reset);
        std::thread::sleep(Duration::from_secs(args.interval));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates() {
        let d = Device {
            ip: "10.0.0.5".parse().ok(),
            mac: Some("aa:bb:cc:dd:ee:ff".into()),
            name: "nas\x1b[2J".into(),
            rtt_ms: Some(1.234),
            new: true,
            ..Default::default()
        };
        assert_eq!(render_template("{ip}\\t{name} {ms}", &d), "10.0.0.5\tnas?[2J 1.23");
        assert_eq!(render_template("{nope} {mac} {", &d), "{nope} aa:bb:cc:dd:ee:ff {");
        assert_eq!(render_template("{label}|{note}", &d), "nas?[2J|NEW");
    }

    /// `find --first vendor:avm -is:gateway`: Der AVM-Router antwortet zuerst und darf den Scan
    /// nicht beenden, sonst bleibt am Ende kein Treffer übrig.
    #[test]
    fn router_preview_does_not_stop_a_search_excluding_the_router() {
        use common::protocol::Host4;
        let router = Host4 { ip: "192.168.1.1".parse().unwrap(), mac: "3c:a6:2f:00:00:01".into(), rtt_ms: Some(0.5) };
        let vendors = Vendors::parse("3CA62F AVM GmbH\n");
        let f = Filter::parse(&["vendor:avm", "!is:gateway"]).unwrap();
        assert!(f.allows_early_stop());
        let d = scan::preview(&router, &vendors, &BTreeMap::new(), true, router.ip.into());
        assert!(d.gateway && !is_hit(&d, &f, false));
        let repeater = Host4 { ip: "192.168.1.9".parse().unwrap(), ..router };
        assert!(is_hit(&scan::preview(&repeater, &vendors, &BTreeMap::new(), true, Some(router.ip)), &f, false));
    }

    #[test]
    fn first_means_first_to_answer() {
        let dev = |ip: &str, mac: Option<&str>| Device {
            ip: ip.parse().ok(),
            mac: mac.map(Into::into),
            ..Default::default()
        };
        // So liefert `matching` die Geräte: nach IP sortiert, mit dem eigenen Rechner dazwischen.
        let mut found = vec![
            dev("10.0.0.2", Some("aa:00:00:00:00:02")),
            dev("10.0.0.5", Some("aa:00:00:00:00:05")), // eigener Rechner, keine ARP-Antwort
            dev("10.0.0.40", Some("aa:00:00:00:00:40")),
        ];
        by_answer_order(&mut found, &["aa:00:00:00:00:40".into(), "aa:00:00:00:00:02".into()]);
        let ips: Vec<String> = found.iter().map(|d| d.ip.unwrap().to_string()).collect();
        assert_eq!(ips, ["10.0.0.40", "10.0.0.2", "10.0.0.5"]);
    }
}
