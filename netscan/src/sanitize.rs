//! Text aus dem Netz (Namen, SSIDs) unschädlich machen, bevor er im Terminal oder in einer
//! CSV-Datei landet. Jeder im Netz kann seinem Gerät einen Namen mit Steuerzeichen geben.

/// Ersetzt Steuerzeichen (z. B. ESC für Terminal-Befehle) und unsichtbare Formatzeichen durch `?`.
pub fn clean(s: &str) -> String {
    s.chars().map(|c| if is_unsafe(c) { '?' } else { c }).collect()
}

/// Steuerzeichen (Cc) und Formatzeichen, mit denen ein Name die Anzeige verfälschen kann:
/// Schreibrichtung umdrehen (U+202E u. a., „Trojan Source“), unsichtbare Zeichen (U+200B, U+2060 …),
/// Zeilen-/Absatztrenner und Tag-Zeichen.
fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{FEFF}'
                | '\u{FFF9}'..='\u{FFFB}'
                | '\u{E0000}'..='\u{E007F}'
        )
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
    fn invisible_and_bidi_chars_are_replaced() {
        assert_eq!(clean("printer\u{202E}gnp.exe"), "printer?gnp.exe");
        assert_eq!(clean("a\u{200B}b\u{2066}c\u{FEFF}d\u{2028}e"), "a?b?c?d?e");
        assert_eq!(clean("Küche 📺 Gerät"), "Küche 📺 Gerät", "normale Unicode-Zeichen bleiben");
    }

    #[test]
    fn csv_formulas_are_neutralized() {
        assert_eq!(csv_cell("=HYPERLINK(\"x\")"), "'=HYPERLINK(\"x\")");
        assert_eq!(csv_cell("-1"), "'-1");
        assert_eq!(csv_cell("nas"), "nas");
    }
}
