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

mod check;
mod install;
mod manifest;
mod sys;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "cargo xtask", about = "Install, remove or check netscan")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Build and install netscan (run as your normal user, not with sudo)
    Install(install::Args),
    /// Remove everything `install` created (your scan data is kept)
    Uninstall {
        /// Only show what would be done
        #[arg(long)]
        dry_run: bool,
        /// Accept all defaults without asking
        #[arg(short, long)]
        yes: bool,
    },
    /// Check the installation without changing anything
    Check {
        /// Check this installation folder instead of the recorded one
        #[arg(long)]
        prefix: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.cmd {
        Cmd::Install(args) => sys::Ctx::new(args.dry_run, args.yes).and_then(|ctx| install::install(&ctx, &args)),
        Cmd::Uninstall { dry_run, yes } => sys::Ctx::new(dry_run, yes).and_then(|ctx| install::uninstall(&ctx)),
        Cmd::Check { prefix } => sys::Ctx::new(false, true).and_then(|ctx| check::check(&ctx, prefix)),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}
