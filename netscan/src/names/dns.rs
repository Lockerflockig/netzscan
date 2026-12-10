//! Namen per DNS-Rückwärtsabfrage über den System-Resolver (`getnameinfo`).
//!
//! So werden auch `/etc/hosts` und die Namen beachtet, die der Router (z. B. FRITZ!Box) per
//! DNS verteilt. Der Resolver blockiert; deshalb laufen die Abfragen in einigen Threads parallel,
//! und was bis zur Frist nicht fertig ist, wird nicht mehr abgewartet.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Instant;

const WORKERS: usize = 16;

/// Ein Name für eine Adresse, `None`, wenn es keinen gibt.
pub fn lookup(ip: Ipv4Addr) -> Option<String> {
    sys_lookup(ip).filter(|name| !name.is_empty() && name.parse::<Ipv4Addr>().is_err())
}

#[cfg(unix)]
fn sys_lookup(ip: Ipv4Addr) -> Option<String> {
    use std::ffi::CStr;
    // SAFETY: sockaddr_in ist vollständig initialisiert; getnameinfo schreibt höchstens
    // `host.len()` Bytes (inklusive Null) in den Puffer.
    unsafe {
        let mut sa: libc::sockaddr_in = std::mem::zeroed();
        sa.sin_family = libc::AF_INET as libc::sa_family_t;
        sa.sin_addr.s_addr = u32::from(ip).to_be();
        let mut host = [0 as libc::c_char; 256];
        let rc = libc::getnameinfo(
            (&raw const sa).cast(),
            size_of::<libc::sockaddr_in>() as libc::socklen_t,
            host.as_mut_ptr(),
            host.len() as libc::socklen_t,
            std::ptr::null_mut(),
            0,
            libc::NI_NAMEREQD,
        );
        if rc != 0 {
            return None;
        }
        Some(CStr::from_ptr(host.as_ptr()).to_string_lossy().into_owned())
    }
}

#[cfg(windows)]
fn sys_lookup(ip: Ipv4Addr) -> Option<String> {
    use windows_sys::Win32::Networking::WinSock::{
        AF_INET, GetNameInfoW, NI_NAMEREQD, SOCKADDR_IN, WSADATA, WSAStartup,
    };
    static STARTED: std::sync::Once = std::sync::Once::new();
    // Winsock muss einmal pro Prozess gestartet sein; ein zusätzlicher Start ist harmlos.
    STARTED.call_once(|| {
        // SAFETY: WSADATA wird nur beschrieben.
        unsafe {
            let mut data: WSADATA = std::mem::zeroed();
            WSAStartup(0x0202, &mut data);
        }
    });
    // SAFETY: SOCKADDR_IN ist vollständig initialisiert; GetNameInfoW schreibt höchstens
    // `host.len()` Zeichen (inklusive Null) in den Puffer.
    unsafe {
        let mut sa: SOCKADDR_IN = std::mem::zeroed();
        sa.sin_family = AF_INET;
        sa.sin_addr.S_un.S_addr = u32::from(ip).to_be();
        let mut host = [0u16; 256];
        let rc = GetNameInfoW(
            (&raw const sa).cast(),
            size_of::<SOCKADDR_IN>() as i32,
            host.as_mut_ptr(),
            host.len() as u32,
            std::ptr::null_mut(),
            0,
            NI_NAMEREQD as i32,
        );
        if rc != 0 {
            return None;
        }
        let n = host.iter().position(|&c| c == 0).unwrap_or(host.len());
        Some(String::from_utf16_lossy(&host[..n]))
    }
}

pub fn resolve(ips: &[Ipv4Addr], deadline: Instant) -> HashMap<Ipv4Addr, String> {
    let queue = Arc::new(Mutex::new(ips.to_vec()));
    let (tx, rx) = mpsc::channel();
    for _ in 0..WORKERS.min(ips.len()) {
        let (queue, tx) = (Arc::clone(&queue), tx.clone());
        // Threads, die nach der Frist noch hängen, laufen still zu Ende und werden nicht abgewartet.
        std::thread::spawn(move || {
            while let Some(ip) = queue.lock().ok().and_then(|mut q| q.pop()) {
                if tx.send((ip, lookup(ip))).is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);
    let mut found = HashMap::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok((ip, Some(name))) => {
                found.insert(ip, name);
            }
            Ok((_, None)) => {}
            Err(_) => break, // Frist vorbei oder alle fertig
        }
    }
    found
}
