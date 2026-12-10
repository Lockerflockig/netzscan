//! Installer für netscan.
//!
//! ```text
//! cargo xtask install      bauen + installieren (fragt nach dem Ordner; root-Schritte per sudo/doas)
//! cargo xtask install --gui  zusätzlich die Desktop-App netscan-gui (npm + WebKitGTK 4.1)
//! cargo xtask uninstall    alles entfernen, was install angelegt hat
//! cargo xtask check        Installation prüfen, ohne etwas zu ändern
//! ```
//!
//! Jeder Befehl mit root-Rechten wird vor dem Ausführen angezeigt; `--dry-run` zeigt nur an.

#[cfg(unix)]
mod check;
#[cfg(unix)]
mod install;
#[cfg(unix)]
mod manifest;
#[cfg(unix)]
mod run;
#[cfg(unix)]
mod sys;

#[cfg(unix)]
fn main() -> std::process::ExitCode {
    run::main()
}

#[cfg(not(unix))]
fn main() -> std::process::ExitCode {
    eprintln!("cargo xtask installs netscan on Linux. On Windows, use the netscan setup (see docs/windows.md).");
    std::process::ExitCode::FAILURE
}
