//! netscan – zeigt alle Geräte im gerade verbundenen Netz.
//!
//! Aufbau siehe KONZEPT.md. Kurz: dieser Teil läuft ohne Sonderrechte und startet für den
//! eigentlichen Scan `netscan-probe`, das als einziges `cap_net_raw` hat.

mod cli;
mod commands;
mod device;
mod history;
mod migrate;
mod names;
mod probe;
mod sanitize;
mod scan;
mod store;
mod table;
mod ui;
mod vendor;

use std::process::ExitCode;

use clap::{CommandFactory, Parser};

use cli::{Cli, Cmd, ScanArgs};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match &cli.cmd {
        // Ohne Unterbefehl: scannen. Ab Schritt 7 startet hier im Terminal die TUI.
        None => commands::scan(&ScanArgs::default()),
        Some(Cmd::Scan(args)) => commands::scan(args),
        Some(Cmd::Ignore { cmd }) => commands::ignore(cmd),
        Some(Cmd::Net { cmd }) => commands::net(cmd),
        Some(Cmd::History { cmd }) => commands::history(cmd.as_ref()),
        Some(Cmd::Completions { shell }) => {
            // Erst in einen Puffer: so führt ein geschlossenes Rohr (`| head`) nicht zum Absturz.
            let mut buf = Vec::new();
            clap_complete::generate(*shell, &mut Cli::command(), "netscan", &mut buf);
            std::io::Write::write_all(&mut std::io::stdout(), &buf).ok();
            Ok(())
        }
        Some(Cmd::Find { .. }) | Some(Cmd::Watch) => not_yet(8),
        Some(Cmd::Alias) | Some(Cmd::Wol) => not_yet(9),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let s = ui::style();
            eprintln!("{}{e:#}{}", s.red, s.reset);
            ExitCode::FAILURE
        }
    }
}

fn not_yet(step: u8) -> anyhow::Result<()> {
    anyhow::bail!("not implemented yet (step {step} in KONZEPT.md)")
}
