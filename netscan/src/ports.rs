//! Offene TCP-Ports eines Geräts prüfen (`netscan ports`, Rechtsklick in der GUI).
//!
//! Geprüft wird mit einem ganz normalen Verbindungsaufbau (`connect`), deshalb braucht das
//! keine Sonderrechte. Erlaubt sind nur Adressen im gerade verbundenen Netz: netscan ist für
//! das eigene Netz gedacht, nicht für fremde Rechner im Internet.
//!
//! Ports werden in **Kategorien** gewählt (`web`, `remote` …). Eigene Kategorien stehen in
//! `~/.config/netscan/ports.toml`; die GUI schreibt dieselbe Datei:
//!
//! ```toml
//! [categories]
//! kameras = "554, 8000-8010"
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use crate::cli::PortsArgs;
use crate::sanitize::clean;
use crate::store;

/// So lange wird pro Port auf eine Antwort gewartet. Im LAN antworten geschlossene Ports sofort.
pub const TIMEOUT: Duration = Duration::from_millis(400);
/// So viele Verbindungen laufen gleichzeitig – genug für Tempo, wenig genug für schwache Geräte.
const WORKERS: usize = 64;
/// Höchstens so viele eigene Kategorien.
pub const MAX_CATEGORIES: usize = 32;

/// Eine Gruppe von Ports, z. B. „web“ = 80, 443, 8080 …
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    pub name: String,
    pub ports: Vec<u16>,
    /// Eigene Kategorie aus `ports.toml` (sonst eingebaut).
    pub custom: bool,
}

/// Die eingebauten Kategorien.
pub fn builtin() -> Vec<Category> {
    let c = |name: &str, ports: &[u16]| Category { name: name.into(), ports: ports.to_vec(), custom: false };
    vec![
        c("web", &[80, 443, 8000, 8080, 8443, 8888]),
        c("remote", &[22, 23, 3389, 5900]),
        c("files", &[21, 139, 445, 548, 873, 2049]),
        c("printers", &[515, 631, 9100]),
        c("media", &[554, 1935, 7000, 8008, 8009, 8096, 32400]),
        c("smart-home", &[1400, 1883, 6668, 8123, 8883]),
        c("mail", &[25, 110, 143, 465, 587, 993, 995]),
        c("databases", &[3306, 5432, 6379, 9200, 27017]),
    ]
}

/// Bekannter Dienst hinter einem Port (nur zur Anzeige).
pub fn service(port: u16) -> &'static str {
    match port {
        21 => "ftp",
        22 => "ssh",
        23 => "telnet",
        25 => "smtp",
        53 => "dns",
        80 => "http",
        110 => "pop3",
        139 => "netbios",
        143 => "imap",
        443 => "https",
        445 => "smb",
        465 | 587 => "smtp submission",
        515 => "lpd",
        548 => "afp",
        554 => "rtsp",
        631 => "ipp",
        873 => "rsync",
        993 => "imaps",
        995 => "pop3s",
        1400 => "sonos",
        1883 => "mqtt",
        1935 => "rtmp",
        2049 => "nfs",
        3306 => "mysql",
        3389 => "rdp",
        5432 => "postgresql",
        5900 => "vnc",
        6379 => "redis",
        6668 => "tuya",
        7000 => "airplay",
        8000 | 8080 | 8888 => "http-alt",
        8008 | 8009 => "cast",
        8096 => "jellyfin",
        8123 => "home assistant",
        8443 => "https-alt",
        8883 => "mqtt tls",
        9100 => "jetdirect",
        9200 => "elasticsearch",
        27017 => "mongodb",
        32400 => "plex",
        _ => "",
    }
}

/// `"22, 80-90 443"` → sortierte Liste ohne Doppelte. Port 0 und verdrehte Bereiche sind Fehler.
pub fn parse_ports(spec: &str) -> Result<Vec<u16>, String> {
    let mut out = BTreeSet::new();
    for part in spec.split(|c: char| c == ',' || c.is_whitespace()).filter(|p| !p.is_empty()) {
        let num = |s: &str| match s.trim().parse::<u16>() {
            Ok(0) | Err(_) => Err(format!("invalid port '{s}' (allowed: 1–65535)")),
            Ok(n) => Ok(n),
        };
        match part.split_once('-') {
            Some((a, b)) => {
                let (a, b) = (num(a)?, num(b)?);
                if a > b {
                    return Err(format!("invalid range '{part}' (start is after end)"));
                }
                out.extend(a..=b);
            }
            None => {
                out.insert(num(part)?);
            }
        }
    }
    if out.is_empty() {
        return Err("no ports given (example: 22, 80-90)".into());
    }
    Ok(out.into_iter().collect())
}

/// Gegenstück zu [`parse_ports`]: `[22, 80, 81, 82]` → `"22, 80-82"`.
pub fn format_ports(ports: &[u16]) -> String {
    let mut sorted: Vec<u16> = ports.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut parts = Vec::new();
    let mut i = 0;
    while i < sorted.len() {
        let start = sorted[i];
        while i + 1 < sorted.len() && sorted[i + 1] == sorted[i] + 1 {
            i += 1;
        }
        parts.push(if sorted[i] == start { start.to_string() } else { format!("{start}-{}", sorted[i]) });
        i += 1;
    }
    parts.join(", ")
}

/// Erlaubte Namen eigener Kategorien: Kleinbuchstaben, Ziffern, `-` und `_`, höchstens 32 Zeichen.
/// So landen sie ohne Anführungszeichen sicher in `ports.toml`.
pub fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PortsFile {
    #[serde(default)]
    categories: BTreeMap<String, String>,
}

/// `~/.config/netscan/ports.toml` (neben `config.toml`).
pub fn path() -> Option<PathBuf> {
    crate::config::path().map(|p| p.with_file_name("ports.toml"))
}

/// Eigene Kategorien aus `ports.toml`. Keine Datei → keine; kaputte Datei → Fehler mit Pfad.
pub fn load_custom() -> Result<Vec<Category>> {
    let Some(p) = path() else { return Ok(Vec::new()) };
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", p.display())),
    };
    parse_custom(&text).with_context(|| format!("{} is invalid", p.display()))
}

fn parse_custom(text: &str) -> Result<Vec<Category>> {
    let file: PortsFile = toml::from_str(text)?;
    file.categories
        .into_iter()
        .take(MAX_CATEGORIES)
        .map(|(name, spec)| {
            if !valid_name(&name) {
                bail!("invalid category name '{}' (use a-z, 0-9, - and _)", clean(&name));
            }
            let ports = parse_ports(&spec).map_err(|e| anyhow!("category '{name}': {e}"))?;
            Ok(Category { name, ports, custom: true })
        })
        .collect()
}

/// Speichert die eigenen Kategorien (ersetzt die ganze Datei).
pub fn save_custom(cats: &[Category]) -> Result<()> {
    let p = path().ok_or_else(|| anyhow!("no folder for settings (HOME or APPDATA is not set)"))?;
    if cats.len() > MAX_CATEGORIES {
        bail!("at most {MAX_CATEGORIES} own categories");
    }
    let mut text = String::from(
        "# Own port categories for `netscan ports` and netscan-gui.\n\
         # A category with the name of a built-in one replaces it.\n\n[categories]\n",
    );
    for c in cats {
        if !valid_name(&c.name) {
            bail!("invalid category name '{}' (use a-z, 0-9, - and _)", clean(&c.name));
        }
        if c.ports.is_empty() || c.ports.contains(&0) {
            bail!("category '{}' needs ports between 1 and 65535", c.name);
        }
        text.push_str(&format!("{} = \"{}\"\n", c.name, format_ports(&c.ports)));
    }
    let dir = p.parent().ok_or_else(|| anyhow!("invalid path"))?;
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    store::write_atomic(&p, text.as_bytes())
}

/// Eingebaute und eigene Kategorien; eine eigene mit gleichem Namen ersetzt die eingebaute.
pub fn categories() -> Result<Vec<Category>> {
    Ok(merge(builtin(), load_custom()?))
}

fn merge(builtin: Vec<Category>, custom: Vec<Category>) -> Vec<Category> {
    let mut out: Vec<Category> = builtin.into_iter().filter(|b| !custom.iter().any(|c| c.name == b.name)).collect();
    out.extend(custom);
    out
}

/// Ports aus Kategorien (`web,remote`) und/oder einer eigenen Angabe (`22, 8000-8100`).
/// Ohne beides: alle Kategorien.
pub fn select(cats: &[Category], names: &[String], spec: Option<&str>) -> Result<Vec<u16>> {
    let mut out = BTreeSet::new();
    for n in names {
        let c = cats.iter().find(|c| c.name.eq_ignore_ascii_case(n.trim())).ok_or_else(|| {
            let known: Vec<&str> = cats.iter().map(|c| c.name.as_str()).collect();
            anyhow!("unknown port category '{}' – known: {}", clean(n), known.join(", "))
        })?;
        out.extend(&c.ports);
    }
    if let Some(spec) = spec {
        out.extend(parse_ports(spec).map_err(|e| anyhow!(e))?);
    }
    if names.is_empty() && spec.is_none() {
        out.extend(cats.iter().flat_map(|c| c.ports.iter().copied()));
    }
    Ok(out.into_iter().collect())
}

/// Darf diese Adresse geprüft werden? Nur Geräte im gerade verbundenen Netz.
pub fn check_target(ip: Ipv4Addr) -> Result<()> {
    let cur = common::netinfo::detect().map_err(|e| anyhow!(e))?;
    let own = common::Net4::containing(cur.ip, cur.prefix).unwrap_or(cur.net);
    if !own.contains(ip) {
        bail!("{ip} is not on the current network ({own}) – netscan only checks devices on your own network");
    }
    Ok(())
}

/// Fortschritt einer Port-Prüfung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Dieser Port ist offen.
    Open(u16),
    /// So viele von allen sind geprüft.
    Checked(usize, usize),
}

/// Was ein einzelner Verbindungsversuch ergab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Verbindung kam zustande.
    Open,
    /// Das Gerät hat abgelehnt (RST): sicher zu.
    Closed,
    /// Keine Antwort in der Wartezeit: gefiltert – oder ein Paket ging verloren.
    Silent,
}

/// Zweite Runde für stumme Ports: so viele gleichzeitig und so viel länger warten.
const RETRY_WORKERS: usize = 16;
const RETRY_SLOWER: u32 = 3;
/// Mehr stumme Ports werden nicht wiederholt (sonst dauert es Minuten).
const MAX_RETRY: usize = 2048;

/// Prüft die Ports auf mehreren Threads. `cancel` beendet die Prüfung vorzeitig
/// (Rückgabe: bis dahin gefundene offene Ports, sortiert).
///
/// Ports, die gar nicht antworten, bekommen eine zweite, ruhigere Runde – aber nur, wenn das
/// Gerät sonst ablehnt. Router mit Schutz gegen Port-Scans verwerfen bei vielen Versuchen in
/// kurzer Zeit Pakete; ohne zweite Runde fehlen dann offene Ports im Ergebnis.
pub fn scan(
    ip: Ipv4Addr,
    ports: &[u16],
    timeout: Duration,
    cancel: &AtomicBool,
    progress: impl FnMut(Progress),
) -> Vec<u16> {
    scan_with(ports, timeout, cancel, |port, t| probe(ip, port, t), progress)
}

/// [`scan`] mit austauschbarem Verbindungsversuch (für Tests).
fn scan_with(
    ports: &[u16],
    timeout: Duration,
    cancel: &AtomicBool,
    probe: impl Fn(u16, Duration) -> Answer + Sync,
    mut progress: impl FnMut(Progress),
) -> Vec<u16> {
    let total = ports.len();
    let mut open = Vec::new();
    let mut silent = Vec::new();
    let mut closed = false;
    let mut done = 0;
    run(ports, WORKERS, timeout, cancel, &probe, |port, answer| {
        done += 1;
        match answer {
            Answer::Open => {
                open.push(port);
                progress(Progress::Open(port));
            }
            Answer::Closed => closed = true,
            Answer::Silent => silent.push(port),
        }
        progress(Progress::Checked(done, total));
    });
    if closed && !silent.is_empty() && silent.len() <= MAX_RETRY && !cancel.load(Ordering::Relaxed) {
        silent.sort_unstable();
        run(&silent, RETRY_WORKERS, timeout * RETRY_SLOWER, cancel, &probe, |port, answer| {
            if answer == Answer::Open {
                open.push(port);
                progress(Progress::Open(port));
            }
        });
    }
    open.sort_unstable();
    open
}

/// Arbeitet `ports` mit `workers` Threads ab; `each` bekommt jedes Ergebnis.
fn run(
    ports: &[u16],
    workers: usize,
    timeout: Duration,
    cancel: &AtomicBool,
    probe: &(impl Fn(u16, Duration) -> Answer + Sync),
    mut each: impl FnMut(u16, Answer),
) {
    let next = AtomicUsize::new(0);
    let (tx, rx) = mpsc::channel::<(u16, Answer)>();
    std::thread::scope(|s| {
        for _ in 0..workers.min(ports.len()) {
            let tx = tx.clone();
            let next = &next;
            s.spawn(move || {
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&port) = ports.get(i) else { break };
                    if tx.send((port, probe(port, timeout))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        for (port, answer) in rx {
            each(port, answer);
        }
    });
}

/// Ein Verbindungsversuch.
fn probe(ip: Ipv4Addr, port: u16, timeout: Duration) -> Answer {
    let addr = SocketAddr::from((ip, port));
    let result = match socket() {
        Some(sock) => sock.connect_timeout(&addr.into(), timeout),
        None => TcpStream::connect_timeout(&addr, timeout).map(drop),
    };
    match result {
        Ok(()) => Answer::Open,
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => Answer::Closed,
        Err(_) => Answer::Silent,
    }
}

/// Unter Windows ein Socket, der eine Ablehnung (RST) sofort meldet. Ohne das versucht Windows
/// es nach einem RST noch zweimal und meldet erst nach rund einer Sekunde „abgelehnt“ – länger
/// als [`TIMEOUT`]: Jeder geschlossene Port sähe dann wie ein stummer aus und kostete die volle
/// Wartezeit samt zusätzlicher SYN-Pakete.
#[cfg(windows)]
fn socket() -> Option<socket2::Socket> {
    use socket2::{Domain, Socket, Type};
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{SIO_TCP_INITIAL_RTO, TCP_INITIAL_RTO_PARAMETERS, WSAIoctl};
    let sock = Socket::new(Domain::IPV4, Type::STREAM, None).ok()?;
    let params = TCP_INITIAL_RTO_PARAMETERS {
        Rtt: u16::MAX,               // TCP_INITIAL_RTO_UNSPECIFIED_RTT: Standard behalten
        MaxSynRetransmissions: 0xFE, // TCP_INITIAL_RTO_NO_SYN_RETRANSMISSIONS
    };
    let mut returned = 0u32;
    // SAFETY: gültiger Socket, Eingabepuffer zeigt auf `params` mit passender Länge, kein Overlapped.
    unsafe {
        WSAIoctl(
            sock.as_raw_socket() as _,
            SIO_TCP_INITIAL_RTO,
            (&params as *const TCP_INITIAL_RTO_PARAMETERS).cast(),
            std::mem::size_of::<TCP_INITIAL_RTO_PARAMETERS>() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
            None,
        );
    }
    // Klappt das ioctl nicht (alte Windows-Version), ist es nur langsamer: Socket trotzdem nehmen.
    Some(sock)
}

#[cfg(not(windows))]
fn socket() -> Option<socket2::Socket> {
    None
}

/// Merkt sich das Ergebnis beim Gerät: geprüfte Ports werden ersetzt, andere bleiben.
pub fn remember(rec: &mut store::Record, checked: &[u16], open: &[u16]) {
    rec.open_ports.retain(|p| !checked.contains(p));
    rec.open_ports.extend_from_slice(open);
    rec.open_ports.sort_unstable();
    rec.open_ports.dedup();
    rec.ports_checked = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
}

/// `netscan ports`
pub fn command(args: &PortsArgs) -> Result<bool> {
    let cats = categories()?;
    if args.list {
        for c in &cats {
            println!("{:<12} {}{}", c.name, format_ports(&c.ports), if c.custom { "  (own)" } else { "" });
        }
        if let Some(p) = path() {
            println!("\nOwn categories: {}", p.display());
        }
        return Ok(true);
    }
    let target = args.target.as_deref().unwrap_or_default();
    let (id, key, ip) = resolve(target)?;
    let ports = select(&cats, &args.category, args.ports.as_deref())?;
    let open = check_and_remember(&id, key.as_deref(), ip, &ports)?;
    for p in &open {
        println!("{p:>6}  {}", service(*p));
    }
    println!("{} of {} ports open on {ip}.", open.len(), ports.len());
    Ok(true)
}

/// Ziel (IP, MAC oder Alias) → (Netz-ID, Schlüssel des bekannten Geräts, IP). Nur im eigenen Netz.
pub fn resolve(target: &str) -> Result<(String, Option<String>, Ipv4Addr)> {
    let (id, _) = store::current_id()?;
    let known = if store::exists(&id) { Some(store::open(&id)?.data) } else { None };
    let key = known.as_ref().and_then(|st| crate::commands::find_key(st, target));
    let ip = match target.parse::<Ipv4Addr>() {
        Ok(ip) => ip,
        Err(_) => key
            .as_ref()
            .and_then(|k| known.as_ref()?.devices.get(k)?.ip)
            .ok_or_else(|| anyhow!("{} is unknown on this network – use an IP address", clean(target)))?,
    };
    check_target(ip)?;
    Ok((id, key, ip))
}

/// Prüft `ports` auf `ip` (mit Statuszeile) und merkt das Ergebnis beim Gerät `key`.
pub fn check_and_remember(id: &str, key: Option<&str>, ip: Ipv4Addr, ports: &[u16]) -> Result<Vec<u16>> {
    crate::ui::status(&format!("Checking {} ports on {ip} …", ports.len()));
    let cancel = AtomicBool::new(false);
    let open = scan(ip, ports, TIMEOUT, &cancel, |p| {
        if let Progress::Checked(done, all) = p
            && done % 16 == 0
        {
            crate::ui::status(&format!("Checking ports on {ip} … {done}/{all}"));
        }
    });
    crate::ui::status("");
    if let Some(key) = key {
        let mut st = store::open(id)?;
        if let Some(rec) = st.data.devices.get_mut(key) {
            remember(rec, ports, &open);
            st.save()?;
        }
    }
    Ok(open)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn port_lists_parse_and_format() {
        assert_eq!(parse_ports("22, 80-82 443").unwrap(), [22, 80, 81, 82, 443]);
        assert_eq!(parse_ports("443,22,22").unwrap(), [22, 443]);
        assert!(parse_ports("0").is_err() && parse_ports("70000").is_err() && parse_ports("90-80").is_err());
        assert!(parse_ports(" , ").is_err());
        assert_eq!(format_ports(&[443, 80, 81, 82, 22]), "22, 80-82, 443");
        assert_eq!(parse_ports(&format_ports(&[1, 2, 3, 65535])).unwrap(), [1, 2, 3, 65535]);
    }

    #[test]
    fn own_categories_replace_builtin_ones() {
        let own = parse_custom("[categories]\nweb = \"8080\"\nkameras = \"554, 8000-8002\"\n").unwrap();
        let all = merge(builtin(), own);
        let web = all.iter().find(|c| c.name == "web").unwrap();
        assert_eq!(web.ports, [8080]);
        assert!(web.custom);
        assert_eq!(all.iter().filter(|c| c.name == "web").count(), 1);
        assert_eq!(select(&all, &["kameras".into()], Some("22")).unwrap(), [22, 554, 8000, 8001, 8002]);
        assert!(select(&all, &["gibtsnicht".into()], None).is_err());
        assert!(parse_custom("[categories]\n\"Böse Kategorie\" = \"1\"\n").is_err());
        assert!(parse_custom("[categories]\nx = \"0\"\n").is_err());
        assert!(parse_custom("[sonstwas]\n").is_err());
    }

    #[test]
    fn names_are_safe_toml_keys() {
        assert!(valid_name("smart-home") && valid_name("cams_2"));
        assert!(
            !valid_name("")
                && !valid_name("Web")
                && !valid_name("a b")
                && !valid_name("a=\"")
                && !valid_name(&"x".repeat(33))
        );
    }

    #[test]
    fn finds_open_and_closed_ports_on_localhost() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let open_port = listener.local_addr().unwrap().port();
        // Ein zweiter Port, der garantiert zu ist: kurz öffnen und wieder schließen.
        let closed_port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let cancel = AtomicBool::new(false);
        let mut seen = Vec::new();
        let open = scan(Ipv4Addr::LOCALHOST, &[closed_port, open_port], TIMEOUT, &cancel, |p| seen.push(p));
        assert_eq!(open, [open_port]);
        assert!(seen.contains(&Progress::Open(open_port)));
        assert!(seen.contains(&Progress::Checked(2, 2)));
        cancel.store(true, Ordering::Relaxed);
        assert!(scan(Ipv4Addr::LOCALHOST, &[open_port], TIMEOUT, &cancel, |_| {}).is_empty(), "abgebrochen");
    }

    #[test]
    fn silent_ports_get_a_second_calmer_look() {
        // Wie ein Router, der bei vielen Versuchen kurz Pakete verwirft: Port 80 schweigt beim
        // ersten Mal, die übrigen sind sauber geschlossen. Die zweite Runde findet 80 doch noch.
        let tries = std::sync::Mutex::new(Vec::new());
        let probe = |port: u16, t: Duration| {
            tries.lock().unwrap().push((port, t));
            let n = tries.lock().unwrap().iter().filter(|(p, _)| *p == port).count();
            match (port, n) {
                (80, 1) => Answer::Silent,
                (80, _) => Answer::Open,
                _ => Answer::Closed,
            }
        };
        let ports: Vec<u16> = (1..=200).collect();
        let cancel = AtomicBool::new(false);
        let mut seen = Vec::new();
        let open = scan_with(&ports, TIMEOUT, &cancel, probe, |p| seen.push(p));
        assert_eq!(open, [80]);
        assert!(seen.contains(&Progress::Open(80)));
        let tries = tries.into_inner().unwrap();
        assert_eq!(tries.len(), 201, "nur der stumme Port wird wiederholt");
        assert!(tries.iter().any(|&(p, t)| p == 80 && t > TIMEOUT), "mit längerer Wartezeit");
    }

    #[test]
    fn a_device_that_never_answers_is_not_asked_twice() {
        // Firewall verwirft alles: eine zweite Runde brächte nichts außer Wartezeit.
        let count = AtomicUsize::new(0);
        let probe = |_: u16, _: Duration| {
            count.fetch_add(1, Ordering::Relaxed);
            Answer::Silent
        };
        let cancel = AtomicBool::new(false);
        assert!(scan_with(&[22, 80, 443], TIMEOUT, &cancel, probe, |_| {}).is_empty());
        assert_eq!(count.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn results_are_merged_per_port() {
        let mut rec = store::Record { open_ports: vec![22, 80], ..Default::default() };
        remember(&mut rec, &[80, 443], &[443]);
        assert_eq!(rec.open_ports, [22, 443], "80 war geprüft und zu, 22 wurde nicht geprüft");
        assert!(!rec.ports_checked.is_empty());
    }
}
