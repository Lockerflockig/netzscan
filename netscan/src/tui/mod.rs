//! Die Terminal-Oberfläche: `netscan` ohne Unterbefehl in einem Terminal.
//!
//! Der Scan läuft in einem eigenen Thread und schickt seine Ergebnisse über einen Kanal,
//! so bleibt die Oberfläche bedienbar und Geräte erscheinen, sobald sie antworten.
//! - `app.rs`: Zustand und Tasten (ohne Terminal, darum testbar)
//! - `view.rs`: Zeichnen

mod app;
mod view;

use std::ops::ControlFlow;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use anyhow::Result;
use common::protocol::ProbeEvent;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};

use crate::config;
use crate::scan::{self, Progress};
use crate::vendor::Vendors;
use app::{App, Msg};

pub fn run() -> Result<()> {
    // Fehler in der Konfiguration lieber vor dem Umschalten des Terminals melden.
    let cfg = config::load()?;
    let mut terminal = ratatui::init(); // stellt das Terminal auch bei einem Absturz wieder her
    let result = event_loop(&mut terminal, App::new(cfg));
    ratatui::restore();
    result
}

fn event_loop(terminal: &mut DefaultTerminal, mut app: App) -> Result<()> {
    let (tx, rx): (Sender<Msg>, Receiver<Msg>) = mpsc::channel();
    loop {
        if app.want_scan {
            app.scan_started();
            start_scan(tx.clone());
        }
        terminal.draw(|f| view::draw(f, &mut app))?;
        // Auf eine Taste warten, aber höchstens kurz, damit neue Scan-Ergebnisse erscheinen.
        if event::poll(Duration::from_millis(100))?
            && let Event::Key(k) = event::read()?
            && k.kind == KeyEventKind::Press
        {
            app.key(k);
        }
        while let Ok(msg) = rx.try_recv() {
            app.on_msg(msg);
        }
        if app.quit {
            // Ein laufender Scan wird mit dem Programm beendet (der Probe bemerkt das geschlossene Rohr).
            return Ok(());
        }
    }
}

/// Startet einen Scan im Hintergrund. Ist die Oberfläche schon zu, bricht er ab.
fn start_scan(tx: Sender<Msg>) {
    thread::spawn(move || {
        let vendors = Vendors::load_system();
        let (known, first) = scan::known_devices();
        let mut gateway = None;
        let res = scan::run(&scan::Options::default(), |p| {
            let msg = match p {
                Progress::Probe(ProbeEvent::Net(info)) => {
                    gateway = info.gateway;
                    Msg::Net(info.clone())
                }
                Progress::Probe(ProbeEvent::Host(h)) => Msg::Host(scan::preview(h, &vendors, &known, first, gateway)),
                Progress::Names(n) => Msg::Names(n),
                Progress::Probe(_) => return ControlFlow::Continue(()),
            };
            if tx.send(msg).is_err() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
        });
        let _ = tx.send(Msg::Done(res));
    });
}
