//! Zeichnet die TUI: Kopf, Tabelle, Fußzeile und Fenster (Details, Hilfe, Fehler).

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Cell, Clear, Paragraph, Row, Table, Wrap};

use super::app::{App, FilterMode, Input, Popup, Scanning};
use crate::device::Device;
use crate::sanitize::clean;
use crate::table;

const DIM: Style = Style::new().fg(Color::DarkGray);
const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);

pub fn draw(f: &mut Frame, app: &mut App) {
    let head = header(app);
    let [top, body, foot] =
        Layout::vertical([Constraint::Length(head.len() as u16), Constraint::Fill(1), Constraint::Length(1)])
            .areas(f.area());
    f.render_widget(Paragraph::new(head), top);
    devices(f, app, body);
    f.render_widget(footer(app), foot);
    match &app.popup {
        Some(Popup::Detail) => detail(f, app),
        Some(Popup::Help) => help(f),
        Some(Popup::Error(msg)) => error(f, msg),
        None => {}
    }
}

fn header(app: &App) -> Vec<Line<'static>> {
    let h = &app.header;
    let mut first = vec![Span::styled("netscan", BOLD.fg(Color::Cyan))];
    if !h.net.is_empty() {
        let label = clean(&h.label);
        first.push(Span::styled(format!("  {label}"), BOLD));
        if label != h.net {
            first.push(Span::raw(format!(" ({})", h.net)));
        }
        let ip = |i: Option<std::net::Ipv4Addr>| i.map(|i| i.to_string()).unwrap_or_else(|| "-".into());
        first.push(Span::styled(format!("  via {} · own IP {} · gateway {}", h.dev, ip(h.own_ip), ip(h.gateway)), DIM));
    }

    let mut second: Vec<Span> = Vec::new();
    match (&app.scanning, &h.last_scan) {
        (Some(Scanning::Probe { found }), _) => {
            second.push(Span::styled(format!("Scanning … {found} found"), Style::new().fg(Color::Yellow)))
        }
        (Some(Scanning::Names(n)), _) => {
            second.push(Span::styled(format!("Looking up names of {n} devices …"), Style::new().fg(Color::Yellow)))
        }
        (None, Some((time, took))) => {
            second.push(Span::styled(format!("Scan {time} ({:.1} s)", took.as_secs_f32()), DIM))
        }
        (None, None) => {}
    }
    let rows = app.rows();
    let mut parts = vec![if rows.len() == 1 { "1 device".to_string() } else { format!("{} devices", rows.len()) }];
    let (ignored, offline) = app.hidden();
    if ignored > 0 {
        parts.push(format!("{ignored} ignored hidden (h)"));
    }
    if offline > 0 {
        parts.push(format!("{offline} offline hidden (o)"));
    }
    if h.skipped > 0 {
        parts.push(format!("{} addresses not scanned", h.skipped));
    }
    parts.push(format!("sorted by {} (s)", app.sort.name()));
    if !second.is_empty() {
        second.push(Span::styled(" · ", DIM));
    }
    second.push(Span::styled(parts.join(" · "), DIM));
    if !app.filter_text.trim().is_empty() {
        let mode = match app.mode {
            FilterMode::Only => "only matches",
            FilterMode::Highlight => "matches highlighted",
        };
        second.push(Span::styled(" · filter ", DIM));
        second.push(Span::styled(clean(app.filter_text.trim()), BOLD));
        second.push(Span::styled(format!(" ({mode}, Tab)"), DIM));
    }

    let mut lines = vec![Line::from(first), Line::from(second)];
    if !h.note.is_empty() {
        lines.push(Line::styled(clean(&h.note), Style::new().fg(Color::Yellow)));
    }
    lines
}

fn width(rows: &[(&Device, bool)], cell: impl Fn(&Device) -> String, min: usize, max: usize) -> u16 {
    rows.iter().map(|(d, _)| cell(d).chars().count()).max().unwrap_or(0).clamp(min, max) as u16
}

fn devices(f: &mut Frame, app: &mut App, area: Rect) {
    let rows = app.rows();
    let filtering = app.filter.as_ref().is_some_and(|x| !x.is_empty());
    let mark_ignored = rows.iter().any(|(d, _)| d.ignored);
    let has6 = rows.iter().any(|(d, _)| !d.ip6.is_empty());

    let mut head = vec!["IP", "MAC"];
    let mut widths = vec![Constraint::Length(15), Constraint::Length(17)];
    if has6 {
        head.push("IPv6");
        widths.push(Constraint::Length(width(&rows, table::ip6, 4, 30)));
    }
    head.extend(["Vendor", "Name", "ms", "Note"]);
    widths.extend([
        Constraint::Length(width(&rows, table::vendor, 6, 24)),
        Constraint::Length(width(&rows, |d| clean(d.label()), 4, 32)),
        Constraint::Length(6),
        Constraint::Fill(1),
    ]);

    let lines: Vec<Row> = rows
        .iter()
        .map(|(d, hit)| {
            let mut cells = vec![
                Cell::from(d.ip.map(|i| i.to_string()).unwrap_or_else(|| "-".into())),
                Cell::from(d.mac.clone().unwrap_or_else(|| "-".into())),
            ];
            if has6 {
                cells.push(Cell::from(table::ip6(d)));
            }
            cells.extend([
                Cell::from(table::vendor(d)),
                Cell::from(clean(d.label())),
                Cell::from(Line::from(d.rtt_ms.map(|m| format!("{m:.2}")).unwrap_or_default()).right_aligned()),
                Cell::from(table::note(d, mark_ignored)),
            ]);
            Row::new(cells).style(row_style(d, *hit, filtering && app.mode == FilterMode::Highlight))
        })
        .collect();
    let empty = lines.is_empty();

    let t = Table::new(lines, widths)
        .header(Row::new(head).style(BOLD.add_modifier(Modifier::UNDERLINED)))
        .column_spacing(1)
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("▶ ");
    f.render_stateful_widget(t, area, &mut app.table);

    if empty && area.height > 2 {
        let text = if app.scanning.is_some() {
            "waiting for answers …"
        } else if filtering {
            "no device matches the filter (Esc clears it)"
        } else {
            "no devices to show"
        };
        let msg = Rect { y: area.y + 2, height: 1, ..area };
        f.render_widget(Paragraph::new(text).style(DIM).alignment(Alignment::Center), msg);
    }
}

fn row_style(d: &Device, hit: bool, highlighting: bool) -> Style {
    let base = if d.offline || d.ignored {
        DIM
    } else if d.new {
        Style::new().fg(Color::Green)
    } else if d.own || d.gateway {
        Style::new().fg(Color::Cyan)
    } else {
        Style::new()
    };
    match (highlighting, hit) {
        (true, true) => base.add_modifier(Modifier::BOLD).fg(Color::Yellow),
        (true, false) => DIM,
        _ => base,
    }
}

fn footer(app: &App) -> Paragraph<'static> {
    let cursor = Span::styled("█", DIM);
    let line = match &app.input {
        Some(Input::Filter { text, .. }) => {
            let mut l = vec![Span::styled("Filter: ", BOLD), Span::raw(clean(text)), cursor];
            if let Some(e) = &app.filter_error {
                l.push(Span::styled(format!("  {}", clean(e)), Style::new().fg(Color::Red)));
            } else {
                l.push(Span::styled("  Enter keep · Esc undo · e.g. vendor:apple -is:random ip:192.168.1.10-50", DIM));
            }
            Line::from(l)
        }
        Some(Input::Alias { ident, text }) => Line::from(vec![
            Span::styled(format!("Own name for {ident}: "), BOLD),
            Span::raw(clean(text)),
            cursor,
            Span::styled("  Enter save (empty = remove) · Esc cancel", DIM),
        ]),
        None => match &app.message {
            Some((m, true)) => Line::styled(clean(m), Style::new().fg(Color::Red)),
            Some((m, false)) => Line::styled(clean(m), Style::new().fg(Color::Green)),
            None => Line::styled(
                "q quit · ↑↓ move · Enter details · / filter · s sort · h ignored · o offline · i ignore · a name \
                 · w wake · r rescan · ? help",
                DIM,
            ),
        },
    };
    Paragraph::new(line)
}

/// Rechteck in der Mitte von `area`, höchstens so groß wie `area`.
fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h }
}

fn popup(f: &mut Frame, title: &str, lines: Vec<Line>, w: u16, border: Style) {
    // Höhe mit umbrochenen Zeilen: jede Zeile braucht so viele Zeilen, wie sie breiter als das Fenster ist.
    let inner = w.min(f.area().width).saturating_sub(2).max(1) as usize;
    let h: usize = lines.iter().map(|l| l.width().div_ceil(inner).max(1)).sum();
    let area = centered(f.area(), w, h as u16 + 2);
    f.render_widget(Clear, area);
    let block = Block::bordered().title(format!(" {title} ")).border_style(border);
    f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
}

fn detail(f: &mut Frame, app: &App) {
    let Some(d) = app.selected() else { return };
    let field = |k: &str, v: String| {
        Line::from(vec![Span::styled(format!("{k:<12}"), DIM), Span::raw(if v.is_empty() { "-".into() } else { v })])
    };
    let mut lines = vec![
        field("Name", clean(&d.name)),
        field("Own name", clean(&d.alias)),
        field("IPv4", d.ip.map(|i| i.to_string()).unwrap_or_default()),
        field("MAC", d.mac.clone().unwrap_or_default()),
        field("Vendor", clean(&d.vendor)),
    ];
    if d.ip6.is_empty() {
        lines.push(field("IPv6", String::new()));
    }
    for (i, a) in d.ip6.iter().enumerate() {
        lines.push(field(if i == 0 { "IPv6" } else { "" }, a.to_string()));
    }
    lines.extend([
        field("Response", d.rtt_ms.map(|m| format!("{m:.2} ms")).unwrap_or_default()),
        field("First seen", d.first_seen.clone()),
        field("Status", table::note(d, true)),
        Line::raw(""),
        Line::styled("i ignore/unignore · a own name · w wake up · ↑↓ next device · Esc close", DIM),
    ]);
    let title = if d.label().is_empty() { "Device".to_string() } else { clean(d.label()) };
    popup(f, &title, lines, 76, Style::new().fg(Color::Cyan));
}

fn help(f: &mut Frame) {
    let key = |k: &str, v: &str| Line::from(vec![Span::styled(format!("{k:<12}"), BOLD), Span::raw(v.to_string())]);
    let lines = vec![
        key("↑ ↓ j k", "move (PgUp/PgDn, Home/End or g/G jump)"),
        key("Enter", "details of the device"),
        key("/", "filter as you type; Enter keeps it, Esc undoes"),
        key("Esc", "clear the filter"),
        key("Tab", "show only matches / show all and highlight matches"),
        key("s", "sort: IP → MAC → vendor → name → response time → first seen"),
        key("h / o", "show or hide ignored / offline (known, not answering) devices"),
        key("i", "put the device on the ignore list or take it off"),
        key("a", "give the device an own name (alias)"),
        key("w", "send a Wake-on-LAN packet"),
        key("r", "scan again"),
        key("q", "quit"),
        Line::raw(""),
        Line::styled("Filter words (combined with AND, - or ! negates, * is a wildcard):", BOLD),
        Line::raw("  name: vendor: alias: ip: mac:   e.g.  vendor:raspberry  ip:192.168.1.10-50"),
        Line::raw("  is:new is:random-mac is:ipv6 is:ipv6-only is:offline is:ignored is:gateway is:named"),
        Line::raw("  a word without prefix searches name, own name, vendor, IP and MAC"),
        Line::raw("  @name uses a filter saved in ~/.config/netscan/config.toml"),
    ];
    popup(f, "Keys", lines, 92, Style::new().fg(Color::Cyan));
}

fn error(f: &mut Frame, msg: &str) {
    let lines =
        vec![Line::raw(clean(msg)), Line::raw(""), Line::styled("Esc close, then r to try again or q to quit", DIM)];
    popup(f, "Scan failed", lines, 80, Style::new().fg(Color::Red));
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::super::app::tests::sample;
    use super::*;

    fn screen(app: &mut App, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| draw(f, app)).unwrap();
        let buf = t.backend().buffer().clone();
        (0..h)
            .map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>().trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn table_with_header_and_notes() {
        let mut app = sample();
        let s = screen(&mut app, 120, 12);
        assert!(s.contains("Zuhause (192.168.1.0/24)"), "{s}");
        assert!(s.contains("1 ignored hidden (h)"), "{s}");
        assert!(s.contains("IP              MAC"), "{s}");
        assert!(s.contains("▶ 192.168.1.1"), "{s}");
        assert!(s.contains("AVM"), "{s}");
        assert!(s.contains("router/gateway"), "{s}");
        assert!(!s.contains("nas"), "{s}");
        assert!(s.contains("q quit"), "{s}");
    }

    #[test]
    fn detail_popup_lists_all_ipv6() {
        let mut app = sample();
        app.devices[0].ip6 = vec!["fe80::1".parse().unwrap(), "2001:db8::1".parse().unwrap()];
        app.popup = Some(Popup::Detail);
        let s = screen(&mut app, 120, 24);
        assert!(s.contains("2001:db8::1 +1"), "{s}");
        assert!(s.contains("fe80::1"), "{s}");
        assert!(s.contains("Audiovisuelles"), "{s}");
    }

    #[test]
    fn hostile_names_are_cleaned() {
        let mut app = sample();
        app.devices[1].name = "evil\x1b[2J".into();
        let s = screen(&mut app, 120, 12);
        assert!(s.contains("evil?[2J"), "{s}");
    }

    #[test]
    fn small_terminal_does_not_panic() {
        let mut app = sample();
        app.popup = Some(Popup::Help);
        screen(&mut app, 20, 5);
        app.popup = Some(Popup::Detail);
        screen(&mut app, 3, 2);
    }
}
