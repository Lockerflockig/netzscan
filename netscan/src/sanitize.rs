//! Text aus dem Netz (Namen, SSIDs) unschädlich machen, bevor er im Terminal oder in einer
//! CSV-Datei landet. Jeder im Netz kann seinem Gerät einen Namen mit Steuerzeichen geben.

/// Ersetzt Steuerzeichen (z. B. ESC für Terminal-Befehle) durch `?`.
pub fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { '?' } else { c }).collect()
}

/// Wie [`clean`], zusätzlich gegen Formeln in Tabellenkalkulationen:
/// Werte, die mit `= + - @` beginnen, bekommen ein `'` davor.
pub fn csv_cell(s: &str) -> String {
    let c = clean(s);
    if c.starts_with(['=', '+', '-', '@']) { format!("'{c}") } else { c }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_chars_are_replaced() {
        assert_eq!(clean("pc\x1b[2Jboom\n"), "pc?[2Jboom?");
        assert_eq!(clean("Wohnzimmer-TV"), "Wohnzimmer-TV");
        assert_eq!(clean("caf\u{e9}\u{9b}x"), "caf\u{e9}?x");
    }

    #[test]
    fn csv_formulas_are_neutralized() {
        assert_eq!(csv_cell("=HYPERLINK(\"x\")"), "'=HYPERLINK(\"x\")");
        assert_eq!(csv_cell("-1"), "'-1");
        assert_eq!(csv_cell("nas"), "nas");
    }
}
