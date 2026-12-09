//! Zustand der TUI und alles, was ohne Terminal geht (Tasten, Filter, Auswahl).
//! Gezeichnet wird in `view.rs`, die Schleife mit Terminal und Scan-Thread steht in `mod.rs`.

use std::net::Ipv4Addr;
use std::time::Duration;

use anyhow::{Result, bail};
use common::protocol::NetInfo;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::TableState;

use crate::config::{self, Config};
use crate::device::{Device, SortKey, sort_devices};
use crate::filter::Filter;
use crate::sanitize::clean;
use crate::scan::Outcome;
use crate::store::{self, Record};
use crate::wol;

/// Nachricht vom Scan-Thread.
pub enum Msg {
    Net(NetInfo),
    /// Vorläufiges Gerät, sobald es auf ARP geantwortet hat.
    Host(Device),
    /// Probe fertig, jetzt werden Namen für so viele Geräte aufgelöst.
    Names(usize),
    Done(Result<Outcome>),
}

/// Filter: nur passende Geräte zeigen oder alle zeigen und passende hervorheben.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterMode {
    Only,
    Highlight,
}

/// Gerade offene Texteingabe in der Fußzeile.
#[derive(Debug, PartialEq, Eq)]
pub enum Input {
    /// `before` ist der Filter vor dem Bearbeiten (für Esc).
    Filter {
        text: String,
        before: String,
    },
    Alias {
        ident: String,
        text: String,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Popup {
    Detail,
    Help,
    Error(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Scanning {
    Probe { found: usize },
    Names(usize),
}

/// Kopfzeile: was über das Netz bekannt ist.
#[derive(Debug, Default)]
pub struct Header {
    pub label: String,
    pub net: String,
    pub dev: String,
    pub own_ip: Option<Ipv4Addr>,
    pub gateway: Option<Ipv4Addr>,
    pub note: String,
    /// Uhrzeit und Dauer des letzten fertigen Scans.
    pub last_scan: Option<(String, Duration)>,
    pub skipped: usize,
}

pub struct App {
    pub header: Header,
    /// Geräte, die beim letzten Scan geantwortet haben (während des ersten Scans: bisherige Treffer).
    pub devices: Vec<Device>,
    /// Bekannte Geräte, die nicht geantwortet haben.
    pub offline: Vec<Device>,
    pub network_id: Option<String>,
    pub sort: SortKey,
    pub filter_text: String,
    pub filter: Option<Filter>,
    pub filter_error: Option<String>,
    pub mode: FilterMode,
    pub show_ignored: bool,
    pub show_offline: bool,
    pub table: TableState,
    pub input: Option<Input>,
    pub popup: Option<Popup>,
    pub scanning: Option<Scanning>,
    /// Treffer des laufenden Scans direkt anzeigen (nur, solange noch nichts anderes da ist).
    live: bool,
    /// Meldung in der Fußzeile; `true` = Fehler.
    pub message: Option<(String, bool)>,
    pub quit: bool,
    /// Die Schleife soll einen neuen Scan starten.
    pub want_scan: bool,
    config: Config,
}

impl App {
    pub fn new(config: Config) -> App {
        App {
            header: Header::default(),
            devices: Vec::new(),
            offline: Vec::new(),
            network_id: None,
            sort: SortKey::default(),
            filter_text: String::new(),
            filter: None,
            filter_error: None,
            mode: FilterMode::Only,
            show_ignored: false,
            show_offline: false,
            table: TableState::default(),
            input: None,
            popup: None,
            scanning: None,
            live: false,
            message: None,
            quit: false,
            want_scan: true,
            config,
        }
    }

    // ---- Daten vom Scan ----

    pub fn scan_started(&mut self) {
        self.want_scan = false;
        self.scanning = Some(Scanning::Probe { found: 0 });
        self.live = self.devices.is_empty();
    }

    pub fn on_msg(&mut self, msg: Msg) {
        let keep = self.selected_ident();
        match msg {
            Msg::Net(info) => {
                let h = &mut self.header;
                if h.label.is_empty() || h.net != info.net.to_string() {
                    h.label = info.net.to_string();
                }
                h.net = info.net.to_string();
                h.dev = info.dev;
                h.own_ip = Some(info.ip);
                h.gateway = info.gateway;
                h.note = info.note;
            }
            Msg::Host(mut d) => {
                if let Some(Scanning::Probe { found }) = &mut self.scanning {
                    *found += 1;
                }
                if self.live {
                    d.gateway = d.ip.is_some() && d.ip == self.header.gateway;
                    match self.devices.iter_mut().find(|x| x.ident() == d.ident()) {
                        Some(x) => *x = d,
                        None => self.devices.push(d),
                    }
                    sort_devices(&mut self.devices, self.sort);
                }
            }
            Msg::Names(n) => self.scanning = Some(Scanning::Names(n)),
            Msg::Done(Ok(out)) => {
                let snap = out.snapshot;
                self.header = Header {
                    label: snap.label,
                    net: snap.net,
                    dev: snap.dev,
                    own_ip: snap.own_ip,
                    gateway: snap.gateway,
                    note: snap.note,
                    last_scan: Some((snap.time.split(' ').nth(1).unwrap_or(&snap.time).to_string(), out.duration)),
                    skipped: snap.skipped,
                };
                self.network_id = Some(snap.network_id);
                self.devices = snap.devices;
                self.offline = out.offline;
                self.resort();
                self.scanning = None;
                self.live = false;
                if let Some(m) = out.migrated {
                    self.message = Some((m, false));
                } else if out.first_scan {
                    self.message =
                        Some(("First scan of this network – from now on new devices are marked NEW.".into(), false));
                }
            }
            Msg::Done(Err(e)) => {
                self.scanning = None;
                self.live = false;
                self.popup = Some(Popup::Error(format!("{e:#}")));
            }
        }
        self.reselect(keep);
    }

    // ---- Was angezeigt wird ----

    fn active_filter(&self) -> Option<&Filter> {
        self.filter.as_ref().filter(|f| !f.is_empty())
    }

    /// Sichtbare Zeilen: Gerät und ob es zum Filter passt (ohne Filter: immer).
    pub fn rows(&self) -> Vec<(&Device, bool)> {
        let f = self.active_filter();
        let show_offline = self.show_offline || f.is_some_and(Filter::wants_offline);
        let show_ignored = self.show_ignored || f.is_some_and(Filter::wants_ignored);
        let offline: &[Device] = if show_offline { &self.offline } else { &[] };
        self.devices
            .iter()
            .chain(offline)
            .filter(|d| show_ignored || !d.ignored)
            .map(|d| (d, f.is_none_or(|f| f.matches(d))))
            .filter(|(_, hit)| *hit || self.mode == FilterMode::Highlight)
            .collect()
    }

    /// Wie viele ignorierte und offline Geräte gerade ausgeblendet sind.
    pub fn hidden(&self) -> (usize, usize) {
        let f = self.active_filter();
        let ignored = if self.show_ignored || f.is_some_and(Filter::wants_ignored) {
            0
        } else {
            self.devices.iter().filter(|d| d.ignored).count()
        };
        let offline = if self.show_offline || f.is_some_and(Filter::wants_offline) { 0 } else { self.offline.len() };
        (ignored, offline)
    }

    pub fn selected(&self) -> Option<&Device> {
        let rows = self.rows();
        self.table.selected().and_then(|i| rows.get(i)).map(|(d, _)| *d)
    }

    fn selected_ident(&self) -> Option<String> {
        self.selected().map(Device::ident)
    }

    /// Nach einer Änderung wieder dasselbe Gerät auswählen (sonst die nächstliegende Zeile).
    fn reselect(&mut self, ident: Option<String>) {
        let rows = self.rows();
        let pos = ident.and_then(|id| rows.iter().position(|(d, _)| d.ident() == id));
        let n = rows.len();
        let sel = match (pos, self.table.selected()) {
            _ if n == 0 => None,
            (Some(p), _) => Some(p),
            (None, Some(i)) => Some(i.min(n - 1)),
            (None, None) => Some(0),
        };
        self.table.select(sel);
    }

    fn resort(&mut self) {
        sort_devices(&mut self.devices, self.sort);
        sort_devices(&mut self.offline, self.sort);
    }

    fn move_by(&mut self, delta: isize) {
        let n = self.rows().len();
        if n == 0 {
            return;
        }
        let i = self.table.selected().unwrap_or(0) as isize + delta;
        self.table.select(Some(i.clamp(0, n as isize - 1) as usize));
    }

    /// Filtertext übernehmen. Ist er fehlerhaft, bleibt der letzte gültige Filter aktiv.
    pub fn set_filter(&mut self, text: &str) {
        let keep = self.selected_ident();
        self.filter_text = text.to_string();
        let words: Vec<String> = text.split_whitespace().map(String::from).collect();
        match config::expand(&words, &self.config).and_then(|w| Filter::parse(&w)) {
            Ok(f) => {
                self.filter = Some(f);
                self.filter_error = None;
            }
            Err(e) => self.filter_error = Some(e.0),
        }
        self.reselect(keep);
    }

    // ---- Tasten ----

    pub fn key(&mut self, k: KeyEvent) {
        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        if self.input.is_some() {
            self.key_input(k);
            return;
        }
        if let Some(p) = &self.popup {
            // Aus der Detailansicht heraus funktionieren die Aktionstasten weiter.
            let pass = matches!(p, Popup::Detail)
                && matches!(k.code, KeyCode::Char('i' | 'a' | 'w' | 'j' | 'k') | KeyCode::Up | KeyCode::Down);
            if !pass {
                if matches!(k.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | '?')) {
                    self.popup = None;
                }
                return;
            }
        }
        self.message = None;
        let page = 10;
        match k.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Esc if self.active_filter().is_some() => self.set_filter(""),
            KeyCode::Up | KeyCode::Char('k') => self.move_by(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_by(1),
            KeyCode::PageUp => self.move_by(-page),
            KeyCode::PageDown => self.move_by(page),
            KeyCode::Home | KeyCode::Char('g') => self.move_by(isize::MIN / 2),
            KeyCode::End | KeyCode::Char('G') => self.move_by(isize::MAX / 2),
            KeyCode::Enter if self.selected().is_some() => self.popup = Some(Popup::Detail),
            KeyCode::Char('?') => self.popup = Some(Popup::Help),
            KeyCode::Char('s') => {
                let keep = self.selected_ident();
                self.sort = self.sort.next();
                self.resort();
                self.reselect(keep);
            }
            KeyCode::Char('/') => {
                self.input = Some(Input::Filter { text: self.filter_text.clone(), before: self.filter_text.clone() })
            }
            KeyCode::Tab => {
                let keep = self.selected_ident();
                self.mode = match self.mode {
                    FilterMode::Only => FilterMode::Highlight,
                    FilterMode::Highlight => FilterMode::Only,
                };
                self.reselect(keep);
            }
            KeyCode::Char('h') => {
                let keep = self.selected_ident();
                self.show_ignored = !self.show_ignored;
                self.reselect(keep);
            }
            KeyCode::Char('o') => {
                let keep = self.selected_ident();
                self.show_offline = !self.show_offline;
                self.reselect(keep);
            }
            KeyCode::Char('r') if self.scanning.is_none() => self.want_scan = true,
            KeyCode::Char('i') => self.report(Self::toggle_ignore),
            KeyCode::Char('a') => {
                if let Some(d) = self.selected() {
                    self.input = Some(Input::Alias { ident: d.ident(), text: d.alias.clone() });
                }
            }
            KeyCode::Char('w') => self.report(Self::wake),
            _ => {}
        }
    }

    fn key_input(&mut self, k: KeyEvent) {
        let Some(input) = &mut self.input else { return };
        let is_filter = matches!(input, Input::Filter { .. });
        let text = match input {
            Input::Filter { text, .. } | Input::Alias { text, .. } => text,
        };
        let mut changed = true;
        match k.code {
            // Tab wirkt auch beim Tippen: nur Treffer / alle mit Hervorhebung.
            KeyCode::Tab if is_filter => {
                changed = false;
                self.mode = match self.mode {
                    FilterMode::Only => FilterMode::Highlight,
                    FilterMode::Highlight => FilterMode::Only,
                };
            }
            KeyCode::Char(c) => text.push(c),
            KeyCode::Backspace => {
                text.pop();
            }
            _ => changed = false,
        }
        let text = text.clone();
        match (k.code, self.input.take()) {
            // Filter: bei jeder Änderung sofort anwenden.
            (KeyCode::Esc, Some(Input::Filter { before, .. })) => self.set_filter(&before),
            (KeyCode::Enter, Some(Input::Filter { .. })) => {}
            (_, Some(i @ Input::Filter { .. })) => {
                if changed {
                    self.set_filter(&text);
                }
                self.input = Some(i);
            }
            (KeyCode::Esc, Some(Input::Alias { .. })) => {}
            (KeyCode::Enter, Some(Input::Alias { ident, text })) => {
                self.report(|app| app.set_alias(&ident, &text));
            }
            (_, i) => self.input = i,
        }
    }

    /// Führt eine Aktion aus und zeigt ihr Ergebnis in der Fußzeile.
    fn report(&mut self, action: impl FnOnce(&mut App) -> Result<String>) {
        self.message = Some(match action(self) {
            Ok(m) => (m, false),
            Err(e) => (format!("{e:#}"), true),
        });
    }

    // ---- Aktionen ----

    /// Ändert den gespeicherten Eintrag eines Geräts (legt ihn an, falls nötig).
    fn edit_record(&self, ident: &str, change: impl FnOnce(&mut Record)) -> Result<()> {
        if self.scanning.is_some() {
            bail!("please wait until the scan has finished");
        }
        let Some(id) = &self.network_id else { bail!("no finished scan yet") };
        let mut st = store::open(id)?;
        let rec = st.data.devices.entry(ident.to_string()).or_insert_with(|| Record {
            first_seen: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
            ..Default::default()
        });
        change(rec);
        st.save()
    }

    fn device_mut(&mut self, ident: &str) -> Option<&mut Device> {
        self.devices.iter_mut().chain(self.offline.iter_mut()).find(|d| d.ident() == ident)
    }

    fn toggle_ignore(&mut self) -> Result<String> {
        let Some(d) = self.selected() else { bail!("no device selected") };
        if d.own {
            bail!("this computer cannot be ignored");
        }
        let (ident, now) = (d.ident(), !d.ignored);
        self.edit_record(&ident, |r| r.ignored = now)?;
        let keep = self.selected_ident();
        if let Some(d) = self.device_mut(&ident) {
            d.ignored = now;
        }
        self.reselect(keep);
        Ok(if now {
            format!("{ident} is on the ignore list (h shows ignored devices)")
        } else {
            format!("{ident} removed from the ignore list")
        })
    }

    fn set_alias(&mut self, ident: &str, text: &str) -> Result<String> {
        let name = clean(text.trim());
        let alias = if name.is_empty() { None } else { Some(name.clone()) };
        self.edit_record(ident, |r| r.alias = alias)?;
        let keep = self.selected_ident();
        if let Some(d) = self.device_mut(ident) {
            d.alias = name.clone();
        }
        self.resort();
        self.reselect(keep);
        Ok(if name.is_empty() {
            format!("own name of {ident} removed")
        } else {
            format!("{ident} is now called {name}")
        })
    }

    fn wake(&mut self) -> Result<String> {
        let Some(mac) = self.selected().and_then(|d| d.mac.clone()) else { bail!("this device has no known MAC") };
        let to = wol::send(&mac)?;
        Ok(format!("Wake-on-LAN packet for {mac} sent to {}", to.join(", ")))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyEventKind;

    pub fn dev(ip: u8, mac: &str, name: &str, vendor: &str) -> Device {
        Device {
            ip: Some(Ipv4Addr::new(192, 168, 1, ip)),
            mac: Some(mac.into()),
            name: name.into(),
            vendor: vendor.into(),
            rtt_ms: Some(ip as f32 / 10.0),
            ..Default::default()
        }
    }

    pub fn sample() -> App {
        let mut app = App::new(Config::default());
        app.header.label = "Zuhause".into();
        app.header.net = "192.168.1.0/24".into();
        app.header.dev = "wlan0".into();
        app.devices = vec![
            dev(1, "3c:a6:2f:00:00:01", "fritz.box", "AVM Audiovisuelles Marketing und Computersysteme GmbH"),
            dev(20, "b8:27:eb:00:00:20", "pi", "Raspberry Pi Foundation"),
            Device { ignored: true, ..dev(30, "00:11:32:00:00:30", "nas", "Synology Incorporated") },
            dev(40, "00:00:94:00:00:40", "drucker", "Asante Technologies"),
        ];
        app.devices[0].gateway = true;
        app.offline = vec![Device { offline: true, ..dev(50, "aa:bb:cc:00:00:50", "laptop", "") }];
        app.want_scan = false;
        app.reselect(None);
        app
    }

    fn press(app: &mut App, code: KeyCode) {
        app.key(KeyEvent::new_with_kind(code, KeyModifiers::NONE, KeyEventKind::Press));
    }

    fn typ(app: &mut App, s: &str) {
        s.chars().for_each(|c| press(app, KeyCode::Char(c)));
    }

    fn names(app: &App) -> Vec<String> {
        app.rows().iter().map(|(d, _)| d.name.clone()).collect()
    }

    #[test]
    fn hides_ignored_and_offline_until_toggled() {
        let mut app = sample();
        assert_eq!(names(&app), ["fritz.box", "pi", "drucker"]);
        assert_eq!(app.hidden(), (1, 1));
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Char('o'));
        assert_eq!(names(&app), ["fritz.box", "pi", "nas", "drucker", "laptop"]);
    }

    #[test]
    fn live_filter_and_highlight_mode() {
        let mut app = sample();
        press(&mut app, KeyCode::Char('/'));
        typ(&mut app, "vendor:rasp");
        assert_eq!(names(&app), ["pi"]);
        // Tab (auch beim Tippen): alle zeigen, Treffer markieren.
        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Enter);
        let rows: Vec<(String, bool)> = app.rows().iter().map(|(d, h)| (d.name.clone(), *h)).collect();
        assert_eq!(rows[1], ("pi".into(), true));
        assert!(!rows[0].1);
        // Esc im normalen Modus hebt den Filter auf.
        press(&mut app, KeyCode::Esc);
        assert!(app.filter.as_ref().is_some_and(Filter::is_empty));
    }

    #[test]
    fn broken_filter_keeps_the_last_valid_one() {
        let mut app = sample();
        app.set_filter("pi");
        app.set_filter("pi is:bogus");
        assert!(app.filter_error.is_some());
        assert_eq!(names(&app), ["pi"]);
        // Esc beim Bearbeiten stellt den Filter von vorher wieder her.
        press(&mut app, KeyCode::Char('/'));
        typ(&mut app, "x");
        assert_eq!(app.filter_text, "pi is:bogusx");
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.input, None);
        assert_eq!(app.filter_text, "pi is:bogus");
    }

    #[test]
    fn examples_in_the_help_are_valid() {
        let mut app = sample();
        for f in ["vendor:apple -is:random ip:192.168.1.10-50", "vendor:raspberry", "!name:*drucker* is:named"] {
            app.set_filter(f);
            assert_eq!(app.filter_error, None, "{f}");
        }
    }

    #[test]
    fn filter_wanting_offline_shows_them() {
        let mut app = sample();
        app.set_filter("is:offline");
        assert_eq!(names(&app), ["laptop"]);
    }

    #[test]
    fn selection_follows_the_device_when_sorting() {
        let mut app = sample();
        press(&mut app, KeyCode::Down); // pi
        assert_eq!(app.selected().unwrap().name, "pi");
        press(&mut app, KeyCode::Char('s')); // MAC
        press(&mut app, KeyCode::Char('s')); // Hersteller
        assert_eq!(app.sort, SortKey::Vendor);
        assert_eq!(app.selected().unwrap().name, "pi");
        press(&mut app, KeyCode::End);
        assert_eq!(app.table.selected(), Some(2));
        press(&mut app, KeyCode::Home);
        assert_eq!(app.table.selected(), Some(0));
    }

    #[test]
    fn actions_wait_for_the_scan() {
        let mut app = sample();
        app.scanning = Some(Scanning::Probe { found: 3 });
        press(&mut app, KeyCode::Char('i'));
        let (msg, err) = app.message.clone().unwrap();
        assert!(err && msg.contains("wait"), "{msg}");
        press(&mut app, KeyCode::Char('r'));
        assert!(!app.want_scan);
    }

    #[test]
    fn live_hosts_appear_while_scanning() {
        let mut app = App::new(Config::default());
        app.scan_started();
        app.on_msg(Msg::Host(dev(7, "02:00:00:00:00:07", "", "")));
        app.on_msg(Msg::Host(dev(3, "02:00:00:00:00:03", "", "")));
        assert_eq!(app.rows().len(), 2);
        assert_eq!(app.scanning, Some(Scanning::Probe { found: 2 }));
        // Die Auswahl bleibt beim zuerst gefundenen Gerät, auch wenn ein anderes davor einsortiert wird.
        assert_eq!(app.selected().unwrap().ip, Some(Ipv4Addr::new(192, 168, 1, 7)));
        assert_eq!(app.table.selected(), Some(1));
        app.on_msg(Msg::Done(Err(anyhow::anyhow!("probe missing"))));
        assert_eq!(app.popup, Some(Popup::Error("probe missing".into())));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.popup, None);
    }
}
