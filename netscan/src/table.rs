//! Tabellenausgabe (ohne TUI) und CSV-Export.

use std::path::Path;

use anyhow::Result;

use crate::device::Device;
use crate::history::Snapshot;
use crate::sanitize::{clean, csv_cell};
use crate::ui::style;
use crate::vendor::is_random_mac;

/// Wie die Tabelle die Ignore-Liste behandelt.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ignored {
    /// Ignorierte Geräte ausblenden (normale Anzeige).
    Hide,
    /// Alle zeigen, ignorierte mit „ignored“ markieren (`--all`, Verlauf).
    Mark,
}

pub fn render(snap: &Snapshot, ignored: Ignored) -> String {
    let s = style();
    let (rows, hidden): (Vec<&Device>, usize) = match ignored {
        Ignored::Hide => {
            let rows: Vec<&Device> = snap.devices.iter().filter(|d| !d.ignored).collect();
            let hidden = snap.devices.len() - rows.len();
            (rows, hidden)
        }
        Ignored::Mark => (snap.devices.iter().collect(), 0),
    };

    let mark = ignored == Ignored::Mark;
    let wv = rows.iter().map(|d| vendor(d).chars().count()).max().unwrap_or(0).clamp(6, 30);
    let wn = rows.iter().map(|d| clean(d.label()).chars().count()).max().unwrap_or(0).clamp(4, 30);
    let w6 = rows.iter().map(|d| ip6(d).chars().count()).max().unwrap_or(0).min(42);
    let col6 = |text: &str| if w6 == 0 { String::new() } else { format!(" {:<w6$}", cut(text, w6)) };

    let label =
        if snap.label == snap.net { snap.net.clone() } else { format!("{} ({})", clean(&snap.label), snap.net) };
    let own_ip = snap.own_ip.map(|i| i.to_string()).unwrap_or_else(|| "-".into());
    let gw = snap.gateway.map(|i| i.to_string()).unwrap_or_else(|| "-".into());
    let time = snap.time.split(' ').nth(1).unwrap_or(&snap.time);
    let mut out = vec![format!(
        "{b}Network: {label}{r} via {} · own IP {own_ip} · gateway {gw} · {b}{} devices{r} · {time}",
        snap.dev,
        rows.len(),
        b = s.bold,
        r = s.reset
    )];
    if !snap.note.is_empty() {
        out.push(format!("{}{}{}", s.yellow, snap.note, s.reset));
    }
    if hidden > 0 || snap.skipped > 0 {
        let mut parts = Vec::new();
        if hidden > 0 {
            parts.push(format!("{hidden} known hidden"));
        }
        if snap.skipped > 0 {
            parts.push(format!("{} addresses not scanned", snap.skipped));
        }
        out.push(format!(
            "{}Ignore list: {}  (show everything: netscan scan --all){}",
            s.dim,
            parts.join(", "),
            s.reset
        ));
    }
    out.push(String::new());
    out.push(format!(
        "{}{:<15} {:<17}{} {:<wv$} {:<wn$} {:>7} Note{}",
        s.bold,
        "IP",
        "MAC",
        col6("IPv6"),
        "Vendor",
        "Name",
        "ms",
        s.reset
    ));
    let line_len = 15 + 1 + 17 + if w6 > 0 { w6 + 1 } else { 0 } + 1 + wv + 1 + wn + 1 + 7 + 1 + 16;
    out.push(format!("{}{}{}", s.dim, "─".repeat(line_len), s.reset));
    if rows.is_empty() {
        out.push(format!("{}(no devices to show){}", s.dim, s.reset));
    }
    for d in rows {
        let n = note(d, mark);
        let color = if d.new {
            s.green
        } else if !n.is_empty() {
            s.cyan
        } else {
            ""
        };
        let ip = d.ip.map(|i| i.to_string()).unwrap_or_else(|| "-".into());
        let ms = d.rtt_ms.map(|m| format!("{m:.2}")).unwrap_or_default();
        out.push(format!(
            "{color}{ip:<15} {:<17}{} {:<wv$} {:<wn$} {ms:>7} {n}{}",
            d.mac.as_deref().unwrap_or("-"),
            col6(&ip6(d)),
            cut(&vendor(d), wv),
            cut(&clean(d.label()), wn),
            if color.is_empty() { "" } else { s.reset },
        ));
    }
    out.join("\n")
}

/// Herstellerspalte: Kurzname, bei zufälliger MAC ein Hinweis.
pub fn vendor(d: &Device) -> String {
    if !d.vendor.is_empty() {
        short_vendor(&clean(&d.vendor))
    } else if d.mac.as_deref().is_some_and(is_random_mac) {
        "(random MAC)".into()
    } else {
        String::new()
    }
}

/// IPv6-Spalte: beste Adresse, dazu die Anzahl weiterer.
pub fn ip6(d: &Device) -> String {
    match (d.best_ip6(), d.ip6.len()) {
        (None, _) => String::new(),
        (Some(a), 1) => a.to_string(),
        (Some(a), n) => format!("{a} +{}", n - 1),
    }
}

/// Hinweisspalte; „ignored“ nur, wenn ignorierte Geräte überhaupt angezeigt werden.
pub fn note(d: &Device, mark_ignored: bool) -> String {
    let mut n = Vec::new();
    if d.conflict {
        n.push("IP CONFLICT");
    }
    if d.own {
        n.push("this device");
    }
    if d.gateway {
        n.push("router/gateway");
    }
    if d.new {
        n.push("NEW");
    }
    if d.ipv6_only() {
        n.push("IPv6 only");
    }
    if d.offline {
        n.push("offline");
    }
    if d.ignored && mark_ignored {
        n.push("ignored");
    }
    n.join(", ")
}

pub fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { s.chars().take(n.saturating_sub(1)).chain(['…']).collect() }
}

const VENDOR_ALIAS: &[(&str, &str)] = &[
    ("avm audiovisuelles", "AVM"),
    ("hewlett packard", "HP"),
    ("xiamen yealink", "Yealink"),
    ("yealink(xiamen)", "Yealink"),
    ("raspberry pi", "Raspberry Pi"),
    ("seiko epson", "Epson"),
    ("brother industries", "Brother"),
    ("top victory", "Top Victory (AOC/Philips)"),
    ("fujitsu technology", "Fujitsu"),
    ("giga-byte", "Gigabyte"),
    ("tp-link", "TP-Link"),
    ("routerboard", "MikroTik"),
    ("intel corporate", "Intel"),
    ("amazon technologies", "Amazon"),
    ("samsung electronics", "Samsung"),
    ("apple", "Apple"),
    ("ubiquiti", "Ubiquiti"),
    ("lancom", "LANCOM"),
    ("cisco", "Cisco"),
    ("dell", "Dell"),
    ("lenovo", "Lenovo"),
    ("microsoft", "Microsoft"),
    ("synology", "Synology"),
    ("qnap", "QNAP"),
];

const SUFFIXES: &[&str] = &[
    "gmbh",
    "inc",
    "inc.",
    "ltd",
    "ltd.",
    "co",
    "co.",
    "corp",
    "corp.",
    "corporation",
    "corporate",
    "technologies",
    "technology",
    "electronics",
    "systems",
    "industries",
    "network",
    "trading",
    "solutions",
    "sas",
    "ag",
    "limited",
    "communications",
    "international",
    "terminals",
    "llc",
    "s.a.",
    "b.v.",
    "kg",
    "&",
    "and",
    "und",
];

/// Kurzer Herstellername für die Tabelle (CSV und Verlauf behalten den vollen Namen).
pub fn short_vendor(v: &str) -> String {
    let low = v.to_lowercase();
    if let Some((_, alias)) = VENDOR_ALIAS.iter().find(|(k, _)| low.starts_with(k)) {
        return (*alias).to_string();
    }
    // Klammern entfernen, dann Rechtsform-Wörter am Ende abschneiden.
    let mut plain = String::new();
    let mut depth = 0u32;
    for c in v.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let mut words: Vec<&str> = plain.split_whitespace().collect();
    while words.len() > 1 && SUFFIXES.contains(&words[words.len() - 1].trim_end_matches(',').to_lowercase().as_str()) {
        words.pop();
    }
    let short = words.join(" ").trim_end_matches(',').to_string();
    if short.is_empty() { v.to_string() } else { short }
}

/// Speichert Geräte als CSV (Semikolon, wie die Python-Version).
pub fn export_csv(devices: &[Device], path: &Path) -> Result<()> {
    let mut out = String::from("IP;MAC;IPv6;Vendor;Name;Alias;ms;Note;First seen\n");
    for d in devices {
        let mut note = Vec::new();
        if d.conflict {
            note.push("IP conflict");
        }
        if d.own {
            note.push("this device");
        }
        if d.gateway {
            note.push("router/gateway");
        }
        if d.new {
            note.push("NEW");
        }
        if d.ignored {
            note.push("ignored");
        }
        if d.offline {
            note.push("offline");
        }
        let fields = [
            d.ip.map(|i| i.to_string()).unwrap_or_default(),
            d.mac.clone().unwrap_or_default(),
            d.ip6.iter().map(ToString::to_string).collect::<Vec<_>>().join(" "),
            csv_cell(&d.vendor),
            csv_cell(&d.name),
            csv_cell(&d.alias),
            d.rtt_ms.map(|m| format!("{m:.2}")).unwrap_or_default(),
            note.join(", "),
            d.first_seen.clone(),
        ];
        let line: Vec<String> = fields
            .iter()
            .map(|f| if f.contains([';', '"', '\n']) { format!("\"{}\"", f.replace('"', "\"\"")) } else { f.clone() })
            .collect();
        out.push_str(&line.join(";"));
        out.push('\n');
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vendor_names_are_shortened() {
        assert_eq!(short_vendor("AVM Audiovisuelles Marketing und Computersysteme GmbH"), "AVM");
        assert_eq!(short_vendor("Raspberry Pi Foundation"), "Raspberry Pi");
        assert_eq!(short_vendor("Shenzhen Foo Electronics Co., Ltd."), "Shenzhen Foo");
        assert_eq!(short_vendor("Espressif Inc."), "Espressif");
        assert_eq!(short_vendor("Murata Manufacturing Co. (Japan)"), "Murata Manufacturing");
        assert_eq!(short_vendor("Inc."), "Inc.");
    }

    #[test]
    fn cut_adds_ellipsis() {
        assert_eq!(cut("abcdef", 4), "abc…");
        assert_eq!(cut("abc", 4), "abc");
    }

    #[test]
    fn note_shows_ip_conflict() {
        let d = Device { conflict: true, ..Default::default() };
        assert!(note(&d, false).contains("IP CONFLICT"), "{}", note(&d, false));
    }
}
