//! Startet `netscan-probe` und liest seine Ereignisse.

use std::io::{BufRead, BufReader, Write};
use std::net::Ipv4Addr;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use common::protocol::{Host4, Host6, NetInfo, ProbeEvent};

pub mod sendarp;

/// Pfad zum Probe; der Installer trägt ihn beim Bauen ein (`NETSCAN_PROBE_PATH`).
pub const PROBE_PATH: &str = match option_env!("NETSCAN_PROBE_PATH") {
    Some(p) => p,
    None => "/usr/local/libexec/netscan/netscan-probe",
};

/// Längste erlaubte Laufzeit des Probe.
const TIMEOUT: Duration = Duration::from_secs(60);

fn probe_path() -> PathBuf {
    // Nur in Debug-Builds (cargo run) darf der Pfad zum Ausprobieren überschrieben werden.
    if cfg!(debug_assertions)
        && let Some(p) = std::env::var_os("NETSCAN_PROBE")
    {
        return PathBuf::from(p);
    }
    PathBuf::from(PROBE_PATH)
}

#[derive(Debug)]
pub struct ProbeResult {
    pub info: NetInfo,
    pub hosts: Vec<Host4>,
    pub hosts6: Vec<Host6>,
    pub skipped: usize,
    pub gateway_mac: Option<String>,
    /// `false`, wenn der Scan vorzeitig abgebrochen wurde (`find --first`).
    pub complete: bool,
}

/// Führt einen Scan aus. `on_event` wird für jedes Ereignis sofort aufgerufen (für Live-Anzeige);
/// gibt es `ControlFlow::Break` zurück, wird der Probe beendet und das Teilergebnis geliefert.
pub fn run(exclude: &[Ipv4Addr], on_event: impl FnMut(&ProbeEvent) -> ControlFlow<()>) -> Result<ProbeResult> {
    #[cfg(windows)]
    return sendarp::run(exclude, on_event);
    #[cfg(not(windows))]
    run_probe(exclude, on_event)
}

/// Linux: der Scan läuft im Hilfsprogramm `netscan-probe` mit `cap_net_raw`.
#[cfg_attr(windows, allow(dead_code))]
fn run_probe(exclude: &[Ipv4Addr], mut on_event: impl FnMut(&ProbeEvent) -> ControlFlow<()>) -> Result<ProbeResult> {
    let path = probe_path();
    let mut child = Command::new(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear()
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => {
                anyhow!("{} not found – install netscan with: cargo xtask install", path.display())
            }
            std::io::ErrorKind::PermissionDenied => anyhow!(
                "no permission to run {} – are you in the group 'netscan'? After installing, log out and in \
                 again (or run: newgrp netscan). Check with: cargo xtask check",
                path.display()
            ),
            _ => anyhow!("cannot start {}: {e}", path.display()),
        })?;

    let list: Vec<String> = exclude.iter().map(ToString::to_string).collect();
    if let Some(mut stdin) = child.stdin.take() {
        // Fehler hier (Probe schon beendet) sind egal – das Ergebnis zeigt, was los war.
        let _ = stdin.write_all(serde_json::to_string(&list)?.as_bytes());
    }

    let stdout = child.stdout.take().expect("stdout is piped");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if tx.send(line).is_err() {
                break;
            }
        }
    });

    let deadline = Instant::now() + TIMEOUT;
    let (mut info, mut hosts, mut hosts6, mut done) = (None, Vec::new(), Vec::new(), None);
    let mut stopped = false;
    let result: Result<()> = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let line = match rx.recv_timeout(left) {
            Ok(Ok(line)) => line,
            Ok(Err(e)) => break Err(anyhow!("cannot read from netscan-probe: {e}")),
            Err(mpsc::RecvTimeoutError::Disconnected) => break Ok(()),
            Err(mpsc::RecvTimeoutError::Timeout) => break Err(anyhow!("netscan-probe did not finish in time")),
        };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(ev) = serde_json::from_str::<ProbeEvent>(&line) else {
            break Err(anyhow!("unexpected output from netscan-probe: {line}"));
        };
        let flow = on_event(&ev);
        match ev {
            ProbeEvent::Net(n) => info = Some(n),
            ProbeEvent::Host(h) => hosts.push(h),
            ProbeEvent::Host6(h) => hosts6.push(h),
            ProbeEvent::Done { skipped, gateway_mac } => done = Some((skipped, gateway_mac)),
            ProbeEvent::Error { msg } => break Err(anyhow!(msg)),
        }
        if flow.is_break() && info.is_some() {
            stopped = true;
            break Ok(());
        }
    };
    if result.is_err() || stopped {
        let _ = child.kill();
    }
    let output = child.wait_with_output()?;
    result?;

    let Some(info) = info else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "netscan-probe returned no result{}",
            if stderr.trim().is_empty() { String::new() } else { format!(": {}", stderr.trim()) }
        );
    };
    if stopped {
        let gateway_mac = info.gateway.and_then(common::netinfo::arp_cache_mac);
        return Ok(ProbeResult { info, hosts, hosts6, skipped: 0, gateway_mac, complete: false });
    }
    let (skipped, gateway_mac) = done.ok_or_else(|| anyhow!("netscan-probe stopped before finishing"))?;
    Ok(ProbeResult { info, hosts, hosts6, skipped, gateway_mac, complete: true })
}
