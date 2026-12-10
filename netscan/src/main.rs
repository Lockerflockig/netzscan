//! netscan – zeigt alle Geräte im gerade verbundenen Netz.
//!
//! Aufbau siehe KONZEPT.md. Kurz: dieser Teil läuft ohne Sonderrechte und startet für den
//! eigentlichen Scan `netscan-probe`, das als einziges `cap_net_raw` hat. Die eigentliche Arbeit steckt
//! in der Bibliothek (`lib.rs`), die auch die grafische Oberfläche `netscan-gui` benutzt.

use std::io::IsTerminal;
use std::process::ExitCode;

use clap::{CommandFactory, Parser};
use netscan::cli::{self, Cli, Cmd, ScanArgs};
use netscan::{commands, filter, find, migrate, ports, tui, ui};

fn main() -> ExitCode {
    let cli = Cli::parse_from(cli::protect_negations(std::env::args_os()));
    // Ok(true) = Erfolg, Ok(false) = nichts gefunden (Exit-Code 1, ohne Fehlermeldung).
    let result: anyhow::Result<bool> = match &cli.cmd {
        // Ohne Unterbefehl: im Terminal die Oberfläche, sonst (Rohr, Datei) die Tabelle.
        None if std::io::stdout().is_terminal() && std::io::stdin().is_terminal() => tui::run().map(|()| true),
        None => commands::scan(&ScanArgs::default()).map(|()| true),
        Some(Cmd::Scan(args)) => commands::scan(args).map(|()| true),
        Some(Cmd::Find(args)) => find::find(args),
        Some(Cmd::Watch(args)) => find::watch(args).map(|()| true),
        Some(Cmd::Ignore { cmd }) => commands::ignore(cmd).map(|()| true),
        Some(Cmd::Alias { cmd }) => commands::alias(cmd).map(|()| true),
        Some(Cmd::Net { cmd }) => commands::net(cmd).map(|()| true),
        Some(Cmd::History { cmd }) => commands::history(cmd.as_ref()).map(|()| true),
        Some(Cmd::Wol { target }) => commands::wol(target).map(|()| true),
        Some(Cmd::Ports(args)) => ports::command(args),
        Some(Cmd::Expect { cmd }) => commands::expect(cmd),
        Some(Cmd::Free { all, json }) => commands::free(*all, *json).map(|()| true),
        Some(Cmd::Test { target }) => commands::test(target),
        Some(Cmd::Export { output, history, network }) => {
            commands::export(output.as_deref(), *history, network.as_deref()).map(|()| true)
        }
        Some(Cmd::Import { file, dry_run }) => commands::import(file, *dry_run).map(|()| true),
        Some(Cmd::Migrate { name }) => migrate::command(name.as_deref()).map(|()| true),
        Some(Cmd::Completions { shell }) => {
            // Erst in einen Puffer: so führt ein geschlossenes Rohr (`| head`) nicht zum Absturz.
            let mut buf = Vec::new();
            clap_complete::generate(*shell, &mut Cli::command(), "netscan", &mut buf);
            std::io::Write::write_all(&mut std::io::stdout(), &buf).ok();
            Ok(true)
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            let s = ui::style();
            eprintln!("{}{e:#}{}", s.red, s.reset);
            // Exit-Codes: 0 = OK/gefunden, 1 = nicht gefunden/Fehler, 2 = falsche Bedienung.
            if e.downcast_ref::<filter::UsageError>().is_some() { ExitCode::from(2) } else { ExitCode::FAILURE }
        }
    }
}
