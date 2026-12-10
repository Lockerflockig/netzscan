//! Kommandozeile (clap). Ohne Unterbefehl wird gescannt; später startet dort die TUI.

use std::ffi::OsString;
use std::net::Ipv4Addr;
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
    /// Saved scans of the current network (last 10, see [history] keep in config.toml)
    History {
        #[command(subcommand)]
        cmd: Option<HistoryCmd>,
    },
    /// Wake a device with Wake-on-LAN (MAC, or IP/alias of a known device)
    Wol {
        #[arg(value_name = "MAC|IP|ALIAS")]
        target: String,
    },
    /// Expected devices (e.g. a new server with a fixed IP): add, then check what is really there
    Expect {
        #[command(subcommand)]
        cmd: ExpectCmd,
    },
    /// Free IPv4 addresses in this network (never seen; with --all also those of offline devices)
    Free {
        #[arg(short, long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    /// Quick test of one device: does it answer, how fast, which ports are open
    Test {
        #[arg(value_name = "IP|MAC|ALIAS")]
        target: String,
    },
    /// Save devices, names, ignore list, expected devices, filters and port categories to a file
    Export {
        /// Output file (default: netscan-export-<date>.json)
        #[arg(short, long)]
        output: Option<std::path::PathBuf>,
        /// Include the saved scans (history)
        #[arg(long)]
        history: bool,
        /// Only this network (id or name, see `netscan net list`)
        #[arg(long)]
        network: Option<String>,
    },
    /// Merge an export file into your data (nothing local is overwritten)
    Import {
        file: std::path::PathBuf,
        /// Only show what would change
        #[arg(long)]
        dry_run: bool,
    },
    /// Check which TCP ports of a device are open, e.g. `netscan ports nas -c web,files`
    Ports(PortsArgs),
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
    /// Only scan this address range, e.g. 192.168.1.10-192.168.1.50 or 192.168.1.10-50
    #[arg(long, value_name = "FIRST-LAST", value_parser = parse_range)]
    pub range: Option<(Ipv4Addr, Ipv4Addr)>,
    /// Do not ask known devices again – only look for new ones
    #[arg(long)]
    pub only_new: bool,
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
pub enum ExpectCmd {
    /// Expect a device, e.g. `netscan expect add "HV-Server 3" 192.168.1.47`
    Add {
        name: String,
        ip: std::net::Ipv4Addr,
        /// MAC from the type plate (then only this device counts)
        #[arg(long)]
        mac: Option<String>,
        /// Free text, e.g. where it is
        #[arg(long, default_value = "")]
        note: String,
    },
    /// Show expected devices and their state from the last scan
    List {
        #[arg(long)]
        json: bool,
    },
    /// Scan and compare (exit code 0 = everything as expected)
    Check {
        /// Only these entries (default: all)
        names: Vec<String>,
        /// Keep scanning until nothing is missing any more
        #[arg(long)]
        wait: bool,
        /// Give up after this long (with --wait), e.g. 10m
        #[arg(long, value_name = "DURATION", value_parser = parse_duration)]
        timeout: Option<Duration>,
        /// Seconds between scans (with --wait)
        #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u64).range(2..=3600))]
        interval: u64,
        #[arg(long)]
        json: bool,
    },
    /// Remove an entry
    Rm { name: String },
    /// Remove all entries
    Clear,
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
const VALUE_OPTIONS: &[&str] = &["--csv", "--range", "--sort", "--count", "--format", "--timeout", "--interval"];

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

/// `192.168.1.10-192.168.1.50` oder kurz `192.168.1.10-50` → (erste, letzte Adresse).
pub fn parse_range(s: &str) -> Result<(Ipv4Addr, Ipv4Addr), String> {
    let bad = || format!("invalid range '{s}' (example: 192.168.1.10-50)");
    let (a, b) = s.trim().split_once('-').ok_or_else(bad)?;
    let first: Ipv4Addr = a.trim().parse().map_err(|_| bad())?;
    let b = b.trim();
    let last: Ipv4Addr = match b.parse::<u8>() {
        Ok(n) => {
            let o = first.octets();
            Ipv4Addr::new(o[0], o[1], o[2], n)
        }
        Err(_) => b.parse().map_err(|_| bad())?,
    };
    if u32::from(first) > u32::from(last) {
        return Err(format!("the range '{s}' starts after it ends"));
    }
    Ok((first, last))
}

#[derive(Debug, clap::Args)]
pub struct PortsArgs {
    /// Device on the current network: IP, MAC or own name
    #[arg(value_name = "IP|MAC|ALIAS", required_unless_present = "list")]
    pub target: Option<String>,
    /// Port categories, e.g. web,remote (see --list); default: all
    #[arg(short, long, value_delimiter = ',')]
    pub category: Vec<String>,
    /// Single ports and ranges, e.g. "22, 8000-8100"
    #[arg(short, long)]
    pub ports: Option<String>,
    /// List the port categories (built-in and own ones from ports.toml)
    #[arg(long)]
    pub list: bool,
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
    fn ranges() {
        let ip = |n: u8| Ipv4Addr::new(192, 168, 1, n);
        assert_eq!(parse_range("192.168.1.10-50").unwrap(), (ip(10), ip(50)));
        assert_eq!(parse_range("192.168.1.10 - 192.168.1.50").unwrap(), (ip(10), ip(50)));
        assert!(
            parse_range("192.168.1.50-10").is_err() && parse_range("x-y").is_err() && parse_range("1.2.3.4").is_err()
        );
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
