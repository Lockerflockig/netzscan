//! Kommandozeile (clap). Ohne Unterbefehl wird gescannt; später startet dort die TUI.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use clap::{Parser, Subcommand};

use crate::device::SortKey;

#[derive(Debug, Parser)]
#[command(name = "netscan", version, about = "Shows all devices on the current network")]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: Option<Cmd>,
}

#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Scan once and print a table
    Scan(ScanArgs),
    /// Search for devices, e.g. `netscan find vendor:raspberry`, `netscan find name:drucker --first`
    Find(FindArgs),
    /// Rescan periodically and show what changed (Ctrl+C to stop)
    Watch(WatchArgs),
    /// Manage this network's ignore list (known devices are hidden)
    Ignore {
        #[command(subcommand)]
        cmd: IgnoreCmd,
    },
    /// Own names for devices
    Alias {
        #[command(subcommand)]
        cmd: AliasCmd,
    },
    /// Known networks
    Net {
        #[command(subcommand)]
        cmd: NetCmd,
    },
    /// Saved scans of the current network (last 3)
    History {
        #[command(subcommand)]
        cmd: Option<HistoryCmd>,
    },
    /// Wake a device with Wake-on-LAN (MAC, or IP/alias of a known device)
    Wol {
        #[arg(value_name = "MAC|IP|ALIAS")]
        target: String,
    },
    /// Import data of the old Python netscan (without NAME: list what is there)
    Migrate { name: Option<String> },
    /// Print shell completions
    Completions { shell: clap_complete::Shell },
}

#[derive(Debug, Default, clap::Args)]
pub struct ScanArgs {
    /// Show and scan everything, ignoring the ignore list once
    #[arg(short, long)]
    pub all: bool,
    /// Additionally save the result as CSV
    #[arg(long, value_name = "FILE")]
    pub csv: Option<PathBuf>,
    /// Print JSON instead of a table
    #[arg(long)]
    pub json: bool,
    /// Do not look up device names (faster)
    #[arg(long)]
    pub no_names: bool,
    /// Sort the table
    #[arg(long, value_enum, default_value_t = SortKey::Ip)]
    pub sort: SortKey,
    /// Print a short statistic below the table
    #[arg(long)]
    pub stats: bool,
    /// Only show matching devices (see `netscan help find`)
    #[arg(value_name = "FILTER")]
    pub filter: Vec<String>,
}

/// Filter: `pi`, `name:drucker`, `vendor:raspberry`, `alias:büro`, `ip:192.168.1.50-99`,
/// `ip:192.168.1.0/28`, `mac:b8:27:eb`, `is:new|random-mac|ipv6|ipv6-only|offline|ignored|own|gateway|named`,
/// `-` in front negates (`-vendor:apple`), `*` is a wildcard, `@name` uses a saved filter
/// from ~/.config/netscan/config.toml. Several criteria must all match.
#[derive(Debug, Default, clap::Args)]
pub struct FindArgs {
    /// Stop at the first matching device
    #[arg(long, conflicts_with = "count")]
    pub first: bool,
    /// Stop after N matching devices
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    pub count: Option<u32>,
    /// Only print the IP addresses
    #[arg(long, conflicts_with_all = ["format", "json"])]
    pub ip_only: bool,
    /// Output template, e.g. "{ip} {name}" (fields: ip ip6 mac vendor name alias label ms first_seen note)
    #[arg(long, value_name = "TPL", conflicts_with = "json", allow_hyphen_values = true)]
    pub format: Option<String>,
    /// Print JSON
    #[arg(long)]
    pub json: bool,
    /// Scan again until a device matches
    #[arg(long, conflicts_with = "wait_gone")]
    pub wait: bool,
    /// Scan again until no device matches anymore
    #[arg(long)]
    pub wait_gone: bool,
    /// Give up waiting after this time (e.g. 90s, 10m, 1h)
    #[arg(long, value_name = "DURATION", value_parser = parse_duration)]
    pub timeout: Option<Duration>,
    /// Seconds between scans while waiting
    #[arg(long, value_name = "SEC", default_value_t = 10, value_parser = clap::value_parser!(u64).range(2..))]
    pub interval: u64,
    /// Respect the ignore list (by default find searches everything)
    #[arg(long)]
    pub respect_ignore: bool,
    /// What to look for
    #[arg(required = true, value_name = "FILTER")]
    pub filter: Vec<String>,
}

#[derive(Debug, Default, clap::Args)]
pub struct WatchArgs {
    /// Seconds between scans
    #[arg(long, value_name = "SEC", default_value_t = 30, value_parser = clap::value_parser!(u64).range(5..))]
    pub interval: u64,
    /// Do not look up device names (faster)
    #[arg(long)]
    pub no_names: bool,
    /// Only show matching devices (see `netscan help find`)
    #[arg(value_name = "FILTER")]
    pub filter: Vec<String>,
}

#[derive(Debug, Subcommand)]
pub enum AliasCmd {
    /// Give a device its own name
    Set {
        #[arg(value_name = "IP|MAC|ALIAS")]
        target: String,
        name: String,
    },
    /// Remove the own name of a device
    Rm {
        #[arg(value_name = "IP|MAC|ALIAS")]
        target: String,
    },
    /// List all own names in this network
    List,
}

/// Optionen, die einen Wert erwarten (der Wert darf mit „-“ beginnen).
const VALUE_OPTIONS: &[&str] = &["--csv", "--sort", "--count", "--format", "--timeout", "--interval"];

/// Verneinte Filter wie `-vendor:apple` sähen für clap wie Optionen aus. Bei `scan`, `find`
/// und `watch` wird deshalb aus jedem Wort `-xyz` (mehr als ein Buchstabe) `!xyz`;
/// der Filter versteht beide Schreibweisen. So dürfen Optionen auch hinter dem Filter stehen.
pub fn protect_negations(args: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    let mut out: Vec<OsString> = Vec::new();
    let mut sub: Option<String> = None;
    let mut after_dashdash = false;
    for a in args {
        let text = a.to_string_lossy().into_owned();
        let filtered = matches!(sub.as_deref(), Some("scan" | "find" | "watch"));
        let prev_takes_value = out.last().is_some_and(|p| VALUE_OPTIONS.contains(&p.to_string_lossy().as_ref()));
        if out.is_empty() {
            // Programmname
        } else if sub.is_none() && !text.starts_with('-') {
            sub = Some(text.clone());
        } else if text == "--" {
            after_dashdash = true;
        } else if filtered
            && !after_dashdash
            && !prev_takes_value
            && text.starts_with('-')
            && !text.starts_with("--")
            && text.chars().count() > 2
        {
            out.push(OsString::from(format!("!{}", &text[1..])));
            continue;
        }
        out.push(a);
    }
    out
}

/// `90`, `90s`, `10m`, `1h` → Dauer.
pub fn parse_duration(s: &str) -> Result<Duration, String> {
    let s = s.trim();
    let bad = || format!("invalid duration '{s}' (examples: 90s, 10m, 1h)");
    let (num, unit) = s.find(|c: char| !c.is_ascii_digit()).map_or((s, ""), |i| s.split_at(i));
    let n: u64 = num.parse().map_err(|_| bad())?;
    let factor = match unit {
        "" | "s" => 1,
        "m" | "min" => 60,
        "h" => 3600,
        _ => return Err(bad()),
    };
    // checked_mul: riesige Werte wären sonst ein Absturz (Debug) bzw. still falsch (Release).
    n.checked_mul(factor).map(Duration::from_secs).ok_or_else(bad)
}

#[derive(Debug, Subcommand)]
pub enum IgnoreCmd {
    /// Put devices on the ignore list (IP or MAC); --all-current scans and adds everything found
    Add {
        #[arg(long)]
        all_current: bool,
        #[arg(value_name = "IP|MAC")]
        targets: Vec<String>,
    },
    /// Remove a device from the ignore list
    Rm {
        #[arg(value_name = "IP|MAC")]
        target: String,
    },
    /// Empty the ignore list and switch skip mode off
    Clear,
    /// Show the ignore list
    List,
    /// on: do not scan ignored addresses at all; off: scan them, but hide them
    Skip {
        #[arg(value_parser = ["on", "off"])]
        mode: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum NetCmd {
    /// List all known networks
    List,
    /// Give the current network a name
    Rename { name: String },
}

#[derive(Debug, Subcommand)]
pub enum HistoryCmd {
    /// List saved scans (default)
    List,
    /// Show saved scan N (1 = last)
    Show {
        #[arg(value_parser = clap::value_parser!(u32).range(1..))]
        n: u32,
    },
    /// Differences between two saved scans (default: 2 → 1)
    Compare {
        #[arg(default_value_t = 2, value_parser = clap::value_parser!(u32).range(1..))]
        older: u32,
        #[arg(default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
        newer: u32,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("90").unwrap(), Duration::from_secs(90));
        assert_eq!(parse_duration("10m").unwrap(), Duration::from_secs(600));
        assert_eq!(parse_duration("1h").unwrap(), Duration::from_secs(3600));
        assert!(parse_duration("1d").is_err() && parse_duration("x").is_err());
        assert!(parse_duration("99999999999999999h").is_err(), "Überlauf ist ein Fehler, kein Absturz");
    }

    #[test]
    fn negated_filters_are_not_options() {
        let parse = |a: &[&str]| Cli::try_parse_from(protect_negations(a.iter().map(OsString::from))).unwrap();
        let Some(Cmd::Find(f)) = parse(&["netscan", "find", "-vendor:apple", "drucker", "--first", "-is:offline"]).cmd
        else {
            panic!()
        };
        assert!(f.first);
        assert_eq!(f.filter, ["!vendor:apple", "drucker", "!is:offline"]);
        let Some(Cmd::Find(f)) = parse(&["netscan", "find", "x", "--format", "-{ip}-", "--count", "2"]).cmd else {
            panic!()
        };
        assert_eq!(f.format.as_deref(), Some("-{ip}-"), "Werte von Optionen bleiben unverändert");
        assert_eq!(f.count, Some(2));
        let Some(Cmd::Scan(s)) = parse(&["netscan", "scan", "-a", "-is:new"]).cmd else { panic!() };
        assert!(s.all);
        assert_eq!(s.filter, ["!is:new"]);
        let Some(Cmd::Ignore { cmd: IgnoreCmd::Rm { target } }) = parse(&["netscan", "ignore", "rm", "x"]).cmd else {
            panic!()
        };
        assert_eq!(target, "x");
    }
}
