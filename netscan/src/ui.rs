//! Farben und Statuszeile. Farben nur, wenn stdout ein Terminal ist und `NO_COLOR` nicht gesetzt ist.

use std::io::{IsTerminal, Write};
use std::sync::OnceLock;

pub struct Style {
    pub bold: &'static str,
    pub dim: &'static str,
    pub green: &'static str,
    pub yellow: &'static str,
    pub cyan: &'static str,
    pub red: &'static str,
    pub reset: &'static str,
}

const COLOR: Style = Style {
    bold: "\x1b[1m",
    dim: "\x1b[2m",
    green: "\x1b[32m",
    yellow: "\x1b[33m",
    cyan: "\x1b[36m",
    red: "\x1b[31m",
    reset: "\x1b[0m",
};
const PLAIN: Style = Style { bold: "", dim: "", green: "", yellow: "", cyan: "", red: "", reset: "" };

/// Versteht das Terminal Steuerzeichen? Unter Windows schaltet das den VT-Modus der Konsole ein
/// (die alte Konsole von Windows 10 zeigt sonst `←[32m`); Linux-Terminals können es immer.
fn ansi_ok() -> bool {
    #[cfg(windows)]
    return ratatui::crossterm::ansi_support::supports_ansi();
    #[cfg(not(windows))]
    true
}

pub fn style() -> &'static Style {
    static USE_COLOR: OnceLock<bool> = OnceLock::new();
    let color = *USE_COLOR
        .get_or_init(|| std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none() && ansi_ok());
    if color { &COLOR } else { &PLAIN }
}

/// Fortschritt auf stderr in einer Zeile, die immer wieder überschrieben wird. Leerer Text = löschen.
pub fn status(msg: &str) {
    let mut err = std::io::stderr();
    if !err.is_terminal() || !ansi_ok() {
        return;
    }
    let s = style();
    let _ = if msg.is_empty() { write!(err, "\r\x1b[K") } else { write!(err, "\r\x1b[K{}{msg}{}", s.dim, s.reset) };
    let _ = err.flush();
}
