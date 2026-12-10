//! Scanner für Windows: eine ARP-Anfrage pro Adresse über `SendARP` (IP-Hilfs-API).
//!
//! Braucht weder Administratorrechte noch Npcap. `SendARP` blockiert, bis eine Antwort kommt
//! oder nach etwa einer Sekunde aufgegeben wird; deshalb fragen viele Threads parallel.

use std::net::Ipv4Addr;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, mpsc};

use common::Net4;
#[cfg(windows)]
use {
    super::ProbeResult,
    anyhow::Result,
    common::netinfo,
    common::protocol::{Host4, Host6, NetInfo, ProbeEvent},
};

/// So viele Anfragen laufen gleichzeitig (ein /24 dauert damit wenige Sekunden).
pub const WORKERS: usize = 64;

/// Die Adressen, die gefragt werden: alle im Netz außer der eigenen und den ausgeschlossenen.
pub fn targets(net: &Net4, own: Ipv4Addr, exclude: &[Ipv4Addr]) -> Vec<Ipv4Addr> {
    net.hosts().filter(|ip| *ip != own && !exclude.contains(ip)).collect()
}

/// Ruft `f` für jedes Element in `workers` Threads auf und gibt jedes `Some`-Ergebnis sofort an
/// `sink`. Gibt `sink` `Break` zurück oder wird `stop` gesetzt, nehmen die Threads keine neuen
/// Elemente mehr; laufende Aufrufe werden noch beendet.
pub fn parallel<T: Send, R: Send>(
    items: Vec<T>,
    workers: usize,
    stop: &AtomicBool,
    f: impl Fn(T) -> Option<R> + Sync,
    mut sink: impl FnMut(R) -> ControlFlow<()>,
) {
    let queue = Mutex::new(items.into_iter());
    let (tx, rx) = mpsc::channel();
    std::thread::scope(|scope| {
        for _ in 0..workers.max(1) {
            let (queue, f, tx) = (&queue, &f, tx.clone());
            scope.spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    let Some(item) = queue.lock().ok().and_then(|mut q| q.next()) else { break };
                    if let Some(r) = f(item)
                        && tx.send(r).is_err()
                    {
                        break;
                    }
                }
            });
        }
        drop(tx);
        for r in rx.iter() {
            if sink(r).is_break() {
                stop.store(true, Ordering::SeqCst);
                break;
            }
        }
        // Beim Verlassen von `scope` wird auf die Threads gewartet; `rx` wird vorher fallen
        // gelassen, damit niemand mehr beim Senden hängt (Senden scheitert dann einfach).
        drop(rx);
    });
}

/// Scannt das eigene Netz (Windows). Ereignisse wie bei `netscan-probe` unter Linux.
#[cfg(windows)]
pub fn run(exclude: &[Ipv4Addr], mut on_event: impl FnMut(&ProbeEvent) -> ControlFlow<()>) -> Result<ProbeResult> {
    use std::time::Instant;

    let cur = netinfo::detect().map_err(anyhow::Error::msg)?;
    let info = NetInfo {
        dev: cur.dev.clone(),
        ip: cur.ip,
        mac: netinfo::mac_of(&cur.dev),
        prefix: cur.prefix,
        net: cur.net,
        gateway: cur.gateway,
        note: cur.note.clone(),
        ip6: Vec::new(),
    };
    let mut stopped = on_event(&ProbeEvent::Net(info.clone())).is_break();
    let list = targets(&cur.net, cur.ip, exclude);
    let skipped = cur.net.hosts().filter(|ip| *ip != cur.ip).count() - list.len();
    let own = u32::from_ne_bytes(cur.ip.octets());
    let stop = AtomicBool::new(stopped);
    let mut hosts: Vec<Host4> = Vec::new();
    parallel(
        list,
        WORKERS,
        &stop,
        |ip: Ipv4Addr| {
            let started = Instant::now();
            let mut buf = [0u8; 8];
            let mut len = buf.len() as u32;
            // SAFETY: `buf` hat `len` Bytes; SendARP schreibt höchstens so viele und setzt `len`.
            let rc = unsafe {
                windows_sys::Win32::NetworkManagement::IpHelper::SendARP(
                    u32::from_ne_bytes(ip.octets()),
                    own,
                    buf.as_mut_ptr().cast(),
                    &mut len,
                )
            };
            if rc != 0 || len != 6 {
                return None;
            }
            let mac = netinfo::mac_string(&[buf[0], buf[1], buf[2], buf[3], buf[4], buf[5]]);
            if mac == "00:00:00:00:00:00" || mac == "ff:ff:ff:ff:ff:ff" {
                return None;
            }
            Some(Host4 { ip, mac, rtt_ms: Some(started.elapsed().as_secs_f32() * 1000.0) })
        },
        |h| {
            let flow = on_event(&ProbeEvent::Host(h.clone()));
            hosts.push(h);
            flow
        },
    );
    stopped |= stop.load(std::sync::atomic::Ordering::SeqCst);
    let gateway_mac = cur
        .gateway
        .and_then(|gw| hosts.iter().find(|h| h.ip == gw).map(|h| h.mac.clone()).or_else(|| netinfo::arp_cache_mac(gw)));
    if stopped {
        return Ok(ProbeResult { info, hosts, hosts6: Vec::new(), skipped: 0, gateway_mac, complete: false });
    }
    // IPv6: nur Nachbarn, deren MAC auch per ARP geantwortet hat – so bleibt es bei diesem Netz.
    let macs: std::collections::HashSet<&str> = hosts.iter().map(|h| h.mac.as_str()).collect();
    let mut hosts6 = Vec::new();
    for (ip6, mac) in netinfo::neighbors6() {
        if macs.contains(mac.as_str()) {
            let h = Host6 { ip6, mac };
            let _ = on_event(&ProbeEvent::Host6(h.clone()));
            hosts6.push(h);
        }
    }
    let _ = on_event(&ProbeEvent::Done { skipped, gateway_mac: gateway_mac.clone() });
    Ok(ProbeResult { info, hosts, hosts6, skipped, gateway_mac, complete: true })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    #[test]
    fn targets_skip_own_and_excluded() {
        let net: Net4 = "192.168.1.0/29".parse().unwrap();
        let own = Ipv4Addr::new(192, 168, 1, 3);
        let exclude = [Ipv4Addr::new(192, 168, 1, 5), Ipv4Addr::new(10, 0, 0, 1)];
        let t = targets(&net, own, &exclude);
        let last: Vec<u8> = t.iter().map(|ip| ip.octets()[3]).collect();
        assert_eq!(last, [1, 2, 4, 6]);
    }

    #[test]
    fn parallel_visits_all() {
        let stop = AtomicBool::new(false);
        let mut got = Vec::new();
        parallel(
            (0..200).collect(),
            8,
            &stop,
            |i: u32| i.is_multiple_of(2).then_some(i),
            |r| {
                got.push(r);
                ControlFlow::Continue(())
            },
        );
        got.sort_unstable();
        assert_eq!(got, (0..200).step_by(2).collect::<Vec<_>>());
    }

    #[test]
    fn parallel_stops_early() {
        let stop = AtomicBool::new(false);
        let calls = AtomicUsize::new(0);
        let mut got = 0;
        parallel(
            (0..1000).collect(),
            4,
            &stop,
            |i: u32| {
                calls.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(1));
                Some(i)
            },
            |_| {
                got += 1;
                if got == 5 { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
            },
        );
        assert_eq!(got, 5);
        let n = calls.load(Ordering::SeqCst);
        assert!(n < 100, "{n} calls after stopping");
        assert!(stop.load(Ordering::SeqCst));
    }
}
