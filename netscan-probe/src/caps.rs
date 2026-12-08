//! Alle Linux-Capabilities des eigenen Prozesses abgeben (capset mit leeren Mengen).

use std::io;

const LINUX_CAPABILITY_VERSION_3: u32 = 0x2008_0522;

#[repr(C)]
struct CapHeader {
    version: u32,
    pid: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CapData {
    effective: u32,
    permitted: u32,
    inheritable: u32,
}

/// Leert effective, permitted und inheritable. Danach kann der Prozess keine
/// Fähigkeit mehr zurückbekommen; der schon geöffnete Socket bleibt benutzbar.
pub fn drop_all() -> io::Result<()> {
    let header = CapHeader { version: LINUX_CAPABILITY_VERSION_3, pid: 0 };
    let data = [CapData::default(); 2];
    // SAFETY: capset erwartet einen Header und zwei Datenblöcke (Version 3); beide leben bis zum Ende des Aufrufs.
    let rc = unsafe { libc::syscall(libc::SYS_capset, &raw const header, data.as_ptr()) };
    if rc != 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}
