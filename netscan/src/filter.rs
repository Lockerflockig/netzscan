//! Filter für `scan`, `find`, `watch` und die TUI.
//!
//! ```text
//! pi                     ohne Präfix: sucht in Name, Alias, Hersteller, IP, MAC, IPv6
//! name:drucker           Name (aus DNS/mDNS/NetBIOS)
//! vendor:raspberry       Hersteller
//! alias:büro             eigener Name
//! ip:192.168.1.50        genau diese Adresse
//! ip:192.168.1.50-99     Bereich im letzten Teil (oder ip:192.168.1.50-192.168.1.99)
//! ip:192.168.1.0/28      Netz
//! mac:b8:27:eb           MAC beginnt mit … (Trenner egal)
//! is:new                 is:new, random-mac, ipv6, ipv6-only, offline, ignored, own, gateway, named
//! -vendor:apple          „-“ (oder „!“) davor = NICHT
//! ```
//!
//! Groß-/Kleinschreibung ist egal. Ohne `*` genügt ein Teilwort, mit `*` muss das Muster den
//! ganzen Wert treffen (`name:pi*` = beginnt mit „pi“). Mehrere Kriterien müssen alle passen.

use std::fmt;
use std::net::Ipv4Addr;

use common::Net4;

use crate::device::Device;
use crate::vendor::is_random_mac;

/// Falsche Bedienung (Exit-Code 2).
#[derive(Debug)]
pub struct UsageError(pub String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UsageError {}

#[derive(Debug, Clone, PartialEq)]
struct Pattern {
    text: String,
    /// Mit `*`: die Teile zwischen den Sternen.
    glob: Option<Vec<String>>,
}

impl Pattern {
    fn new(s: &str) -> Pattern {
        let text = s.to_lowercase();
        let glob = text.contains('*').then(|| text.split('*').map(str::to_string).collect());
        Pattern { text, glob }
    }

    fn matches(&self, value: &str) -> bool {
        let v = value.to_lowercase();
        let Some(parts) = &self.glob else { return v.contains(&self.text) };
        // Einfaches Glob nur mit `*`: Anfang und Ende fest, Teile dazwischen der Reihe nach.
        let (first, last) = (&parts[0], &parts[parts.len() - 1]);
        if !v.starts_with(first.as_str()) || v.len() < first.len() + last.len() || !v.ends_with(last.as_str()) {
            return false;
        }
        let mut rest = &v[first.len()..v.len() - last.len()];
        for p in &parts[1..parts.len() - 1] {
            match rest.find(p.as_str()) {
                Some(i) => rest = &rest[i + p.len()..],
                None => return false,
            }
        }
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Flag {
    New,
    RandomMac,
    Ipv6,
    Ipv6Only,
    Offline,
    Ignored,
    Own,
    Gateway,
    Named,
    Conflict,
}

const FLAGS: &[(&str, Flag)] = &[
    ("new", Flag::New),
    ("random-mac", Flag::RandomMac),
    ("random", Flag::RandomMac),
    ("ipv6", Flag::Ipv6),
    ("ipv6-only", Flag::Ipv6Only),
    ("offline", Flag::Offline),
    ("ignored", Flag::Ignored),
    ("own", Flag::Own),
    ("me", Flag::Own),
    ("gateway", Flag::Gateway),
    ("router", Flag::Gateway),
    ("named", Flag::Named),
    ("conflict", Flag::Conflict),
];

#[derive(Debug, Clone, PartialEq)]
enum Cond {
    Any(Pattern),
    Name(Pattern),
    Vendor(Pattern),
    Alias(Pattern),
    IpRange(u32, u32),
    Mac(String),
    Is(Flag),
}

#[derive(Debug, Clone, PartialEq)]
struct Term {
    negate: bool,
    cond: Cond,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    terms: Vec<Term>,
    /// So, wie der Benutzer ihn eingegeben hat (für Anzeigen).
    pub source: String,
}

fn parse_ip(s: &str) -> Result<(u32, u32), String> {
    let bad = || format!("invalid IP filter '{s}' (examples: 192.168.1.5, 192.168.1.50-99, 192.168.1.0/28)");
    if s.contains('/') {
        let n: Net4 = s.parse().map_err(|_| bad())?;
        let start = u32::from(n.addr());
        let size = if n.prefix() == 0 { u32::MAX } else { (1u32 << (32 - n.prefix())) - 1 };
        return Ok((start, start.saturating_add(size)));
    }
    if let Some((a, b)) = s.split_once('-') {
        let start: Ipv4Addr = a.parse().map_err(|_| bad())?;
        let end: Ipv4Addr = match b.parse::<Ipv4Addr>() {
            Ok(ip) => ip,
            Err(_) => {
                let last: u8 = b.parse().map_err(|_| bad())?;
                let o = start.octets();
                Ipv4Addr::new(o[0], o[1], o[2], last)
            }
        };
        let (s, e) = (u32::from(start), u32::from(end));
        return if s <= e { Ok((s, e)) } else { Err(bad()) };
    }
    let ip: Ipv4Addr = s.parse().map_err(|_| bad())?;
    Ok((u32::from(ip), u32::from(ip)))
}

fn parse_term(raw: &str) -> Result<Term, String> {
    if raw.starts_with("--") {
        return Err(format!(
            "'{raw}' looks like an option – put options before a filter that starts with '-', \
             e.g. netscan find {raw} -vendor:apple"
        ));
    }
    // „-“ und „!“ verneinen (die Kommandozeile macht aus `-vendor:x` intern `!vendor:x`).
    let (negate, t) = match raw.strip_prefix(['-', '!']) {
        Some(rest) if !rest.is_empty() => (true, rest),
        Some(_) => return Err("'-' needs a criterion after it, e.g. -vendor:apple".into()),
        None => (false, raw),
    };
    let cond = match t.split_once(':') {
        Some((key, val)) if !val.is_empty() || key == "is" => match key.to_lowercase().as_str() {
            "name" => Cond::Name(Pattern::new(val)),
            "vendor" => Cond::Vendor(Pattern::new(val)),
            "alias" => Cond::Alias(Pattern::new(val)),
            "ip" => {
                let (a, b) = parse_ip(val)?;
                Cond::IpRange(a, b)
            }
            "mac" => {
                let hex: String =
                    val.chars().filter(|c| !matches!(c, ':' | '-' | '.')).collect::<String>().to_lowercase();
                if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) || hex.len() > 12 {
                    return Err(format!("invalid MAC filter '{val}' (example: mac:b8:27:eb)"));
                }
                Cond::Mac(hex)
            }
            "is" => {
                let flag = FLAGS.iter().find(|(n, _)| *n == val.to_lowercase()).map(|(_, f)| *f).ok_or_else(|| {
                    format!(
                        "unknown 'is:{val}' – possible: {}",
                        FLAGS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")
                    )
                })?;
                Cond::Is(flag)
            }
            // Unbekannter Präfix: als normaler Suchtext behandeln (z. B. eine MAC mit Doppelpunkten).
            _ => Cond::Any(Pattern::new(t)),
        },
        _ => Cond::Any(Pattern::new(t)),
    };
    Ok(Term { negate, cond })
}

impl Filter {
    /// Liest Filterwörter; jedes Argument darf mehrere, durch Leerzeichen getrennte Kriterien enthalten.
    pub fn parse<S: AsRef<str>>(args: &[S]) -> Result<Filter, UsageError> {
        let words: Vec<&str> = args.iter().flat_map(|a| a.as_ref().split_whitespace()).collect();
        let terms = words.iter().map(|w| parse_term(w)).collect::<Result<Vec<_>, _>>().map_err(UsageError)?;
        Ok(Filter { terms, source: words.join(" ") })
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// Braucht der Filter aufgelöste Namen?
    pub fn needs_names(&self) -> bool {
        self.terms.iter().any(|t| matches!(t.cond, Cond::Any(_) | Cond::Name(_) | Cond::Is(Flag::Named)))
    }

    /// Sucht der Filter ausdrücklich nach Geräten, die gerade nicht da sind?
    pub fn wants_offline(&self) -> bool {
        self.terms.iter().any(|t| !t.negate && t.cond == Cond::Is(Flag::Offline))
    }

    /// Sucht der Filter ausdrücklich nach ignorierten Geräten?
    pub fn wants_ignored(&self) -> bool {
        self.terms.iter().any(|t| !t.negate && t.cond == Cond::Is(Flag::Ignored))
    }

    /// Darf `find --first/--count` schon während des Scans abbrechen?
    ///
    /// Geprüft wird dann ein vorläufiges Gerät ([`crate::scan::preview`]): ohne Namen und ohne
    /// IPv6-Adressen. Kriterien, die genau davon abhängen, würden dort anders ausfallen als im
    /// fertigen Ergebnis – verneint sogar fälschlich als Treffer (`-is:ipv6` passt auf jede
    /// Vorschau). Gesuchte Offline-Geräte antworten nie, auch dann muss der Scan zu Ende laufen.
    pub fn allows_early_stop(&self) -> bool {
        !self.needs_names() && !self.wants_offline() && !self.terms.iter().any(|t| t.cond == Cond::Is(Flag::Ipv6))
    }

    pub fn matches(&self, d: &Device) -> bool {
        self.terms.iter().all(|t| t.negate != cond_matches(&t.cond, d))
    }
}

fn cond_matches(c: &Cond, d: &Device) -> bool {
    match c {
        Cond::Any(p) => {
            p.matches(&d.name)
                || p.matches(&d.alias)
                || p.matches(&d.vendor)
                || d.ip.is_some_and(|ip| p.matches(&ip.to_string()))
                || d.mac.as_deref().is_some_and(|m| p.matches(m))
                || d.ip6.iter().any(|a| p.matches(&a.to_string()))
        }
        Cond::Name(p) => p.matches(&d.name),
        Cond::Vendor(p) => p.matches(&d.vendor),
        Cond::Alias(p) => p.matches(&d.alias),
        Cond::IpRange(a, b) => d.ip.is_some_and(|ip| (*a..=*b).contains(&u32::from(ip))),
        Cond::Mac(prefix) => d.mac.as_deref().is_some_and(|m| m.replace(':', "").starts_with(prefix.as_str())),
        Cond::Is(f) => match f {
            Flag::New => d.new,
            Flag::RandomMac => d.mac.as_deref().is_some_and(is_random_mac),
            Flag::Ipv6 => !d.ip6.is_empty(),
            Flag::Ipv6Only => d.ipv6_only(),
            Flag::Offline => d.offline,
            Flag::Ignored => d.ignored,
            Flag::Own => d.own,
            Flag::Gateway => d.gateway,
            Flag::Named => !d.name.is_empty() || !d.alias.is_empty(),
            Flag::Conflict => d.conflict,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(ip: &str, mac: &str, vendor: &str, name: &str) -> Device {
        Device {
            ip: ip.parse().ok(),
            mac: Some(mac.into()),
            vendor: vendor.into(),
            name: name.into(),
            ..Default::default()
        }
    }

    fn f(s: &str) -> Filter {
        Filter::parse(&[s]).unwrap()
    }

    #[test]
    fn text_and_fields() {
        let pi = dev("192.168.1.20", "b8:27:eb:12:34:56", "Raspberry Pi Foundation", "octopi");
        let tv = dev("192.168.1.70", "da:a1:19:00:00:01", "", "Wohnzimmer-TV");
        assert!(f("pi").matches(&pi));
        assert!(f("PI").matches(&pi));
        assert!(!f("pi").matches(&tv));
        assert!(f("vendor:raspberry").matches(&pi));
        assert!(f("name:octo*").matches(&pi));
        assert!(!f("name:pi*").matches(&pi), "mit * muss der Anfang passen");
        assert!(f("name:*tv").matches(&tv));
        assert!(f("name:wohn*-*v").matches(&tv));
        assert!(f("192.168.1.2").matches(&pi), "Teilwort der IP");
        assert!(f("vendor:raspberry name:octopi").matches(&pi));
        assert!(!f("vendor:raspberry -name:octopi").matches(&pi));
        assert!(!f("vendor:raspberry !name:octopi").matches(&pi));
    }

    #[test]
    fn ip_ranges() {
        let pi = dev("192.168.1.20", "b8:27:eb:12:34:56", "", "");
        assert!(f("ip:192.168.1.20").matches(&pi));
        assert!(!f("ip:192.168.1.2").matches(&pi), "ip: ist genau, kein Teilwort");
        assert!(f("ip:192.168.1.10-30").matches(&pi));
        assert!(f("ip:192.168.1.10-192.168.1.20").matches(&pi));
        assert!(!f("ip:192.168.1.21-99").matches(&pi));
        assert!(f("ip:192.168.1.16/28").matches(&pi));
        assert!(!f("ip:192.168.1.0/28").matches(&pi));
        assert!(Filter::parse(&["ip:192.168.1.30-10"]).is_err());
        assert!(Filter::parse(&["ip:kaputt"]).is_err());
    }

    #[test]
    fn mac_and_flags() {
        let mut pi = dev("192.168.1.20", "b8:27:eb:12:34:56", "", "");
        assert!(f("mac:b8:27:eb").matches(&pi));
        assert!(f("mac:B8-27-EB-1").matches(&pi));
        assert!(!f("mac:b8:27:ec").matches(&pi));
        assert!(f("b8:27:eb").matches(&pi), "MAC als Suchtext ohne Präfix");
        assert!(!f("is:new").matches(&pi));
        pi.new = true;
        assert!(f("is:new").matches(&pi) && f("-is:ignored").matches(&pi));
        let phone = dev("192.168.1.30", "da:a1:19:00:00:01", "", "");
        assert!(f("is:random-mac").matches(&phone) && !f("is:random").matches(&pi));
        assert!(Filter::parse(&["is:quatsch"]).is_err());
        assert!(Filter::parse(&["-"]).is_err());
        assert!(Filter::parse(&["-vendor:x", "--first"]).unwrap_err().0.contains("option"));
    }

    #[test]
    fn helpers() {
        assert!(f("pi").needs_names() && !f("vendor:x").needs_names());
        assert!(f("is:offline").wants_offline() && !f("-is:offline").wants_offline());
        assert!(f("vendor:avm -is:gateway").allows_early_stop() && f("mac:b8:27:eb").allows_early_stop());
        assert!(!f("pi").allows_early_stop(), "braucht Namen");
        assert!(!f("vendor:x -is:ipv6").allows_early_stop(), "IPv6 fehlt in der Vorschau");
        assert!(!f("is:offline").allows_early_stop());
        assert!(f("").is_empty());
        assert_eq!(Filter::parse(&["vendor:a  ip:10.0.0.1", "x"]).unwrap().terms.len(), 3);
    }

    #[test]
    fn conflict_flag() {
        let d = Device { conflict: true, ..Default::default() };
        assert!(f("is:conflict").matches(&d));
        assert!(!f("is:conflict").matches(&Device::default()));
    }
}
