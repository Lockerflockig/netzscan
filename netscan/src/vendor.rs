//! Hersteller aus der MAC-Adresse.
//!
//! ╔══════════════════════════════════════════════════════════════════════════════╗
//! ║  DEINE AUFGABE ⭐  – alles mit `TODO(du)` markierte                           ║
//! ║                                                                              ║
//! ║  Fertig, wenn `cargo test -p netscan vendor` grün ist.                       ║
//! ║  Bis dahin bleibt die Spalte „Vendor“ in netscan einfach leer.               ║
//! ╚══════════════════════════════════════════════════════════════════════════════╝
//!
//! ## Worum geht's?
//!
//! Die ersten 3 Bytes einer MAC-Adresse (die „OUI“) gehören einem Hersteller.
//! `b8:27:eb:12:34:56` → OUI `B827EB` → „Raspberry Pi Foundation“.
//!
//! Die Zuordnung steht in einer Textdatei, die viele Distros mitbringen. Im nmap-Format
//! sieht sie so aus – 6 Hex-Zeichen, ein Leerzeichen, der Name:
//!
//! ```text
//! # Kommentarzeile
//! B827EB Raspberry Pi Foundation
//! 3CA62F AVM Audiovisuelles Marketing und Computersysteme GmbH
//! ```
//!
//! ## Was du brauchst
//!
//! - `text.lines()` – über alle Zeilen laufen
//! - `line.split_once(' ')` – teilt beim ersten Leerzeichen: `Some(("B827EB", "Raspberry Pi Foundation"))`
//! - `s.chars().all(|c| c.is_ascii_hexdigit())` – nur Hex-Zeichen?
//! - `s.to_ascii_uppercase()`, `s.trim()`, `s.replace(':', "")`
//! - `map.insert(schlüssel, wert)` und `map.get(&schlüssel)` (gibt `Option<&String>` zurück)
//! - Bei `Option<&String>` → `Option<&str>` hilft `.map(|s| s.as_str())`
//! - Für die Zufalls-MAC: `u8::from_str_radix("da", 16)` macht aus Hex-Text eine Zahl,
//!   `zahl & 0x02 != 0` prüft ein einzelnes Bit.
//!
//! Tipp: Fang mit `parse` an, dann `lookup`, dann `is_random_mac`. Nach jedem Teil
//! `cargo test -p netscan vendor` – die Fehlermeldungen sagen dir, was noch fehlt.

use std::collections::HashMap;

/// Hier suchen wir nach der Herstellerliste (die erste lesbare Datei gewinnt).
const SYSTEM_FILES: &[&str] = &[
    "/usr/share/nmap/nmap-mac-prefixes", // nmap-Format (Paket nmap)
    "/usr/share/hwdata/oui.txt",         // IEEE-Format (Paket hwdata) – siehe Zusatzaufgabe
    "/usr/share/ieee-data/oui.txt",      // IEEE-Format (Debian: ieee-data)
    "/usr/share/misc/oui.txt",
];

/// Die eingelesene Herstellerliste: OUI (6 Hex-Zeichen, GROSS) → Herstellername.
#[derive(Debug, Default)]
pub struct Vendors {
    map: HashMap<String, String>,
}

impl Vendors {
    /// Lädt die erste Herstellerliste des Systems, die Einträge liefert. Fertig, nichts zu tun.
    pub fn load_system() -> Vendors {
        for path in SYSTEM_FILES {
            if let Ok(text) = std::fs::read_to_string(path) {
                let v = Vendors::parse(&text);
                if !v.is_empty() {
                    return v;
                }
            }
        }
        Vendors::default()
    }

    /// TODO(du): Liest die Herstellerliste im nmap-Format.
    ///
    /// Regeln:
    /// - Leere Zeilen und Zeilen, die mit `#` beginnen, überspringen.
    /// - Eine gültige Zeile: genau 6 Hex-Zeichen, ein Leerzeichen, dann der Name.
    /// - Der Schlüssel wird GROSS gespeichert (`b827eb` in der Datei → `B827EB`).
    /// - Der Name wird mit `trim()` von Leerzeichen am Rand befreit. Leerer Name → Zeile überspringen.
    /// - Alles andere (kaputte Zeilen) überspringen, nicht abstürzen.
    pub fn parse(text: &str) -> Vendors {
        let map = HashMap::new();
        let _ = text; // ← diese Zeile löschen, sobald du `text` benutzt
        Vendors { map }
    }

    /// TODO(du): Sucht den Hersteller zu einer MAC-Adresse.
    ///
    /// - Erlaubt sind `b8:27:eb:12:34:56`, `B8:27:EB:12:34:56` und `b8-27-eb-12-34-56`.
    /// - Trenner entfernen, die ersten 6 Zeichen nehmen, GROSS machen, nachschlagen.
    /// - Weniger als 6 Zeichen übrig → `None`.
    pub fn lookup(&self, mac: &str) -> Option<&str> {
        let _ = mac; // ← löschen, sobald du `mac` benutzt
        None
    }

    /// Anzahl der Einträge. Fertig.
    #[allow(dead_code)] // wird bisher nur in den Tests benutzt
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Fertig.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

/// TODO(du): Ist das eine zufällige (lokal vergebene) MAC-Adresse?
///
/// Handys und Laptops verwenden pro WLAN oft eine erfundene MAC. Man erkennt sie am
/// zweitniedrigsten Bit (Wert `0x02`) des **ersten** Bytes:
/// `da:a1:19:…` → `0xda` = `1101 1010` → Bit 0x02 ist gesetzt → zufällig.
/// `b8:27:eb:…` → `0xb8` = `1011 1000` → nicht gesetzt → echte Hersteller-MAC.
///
/// Ungültige Eingaben (leer, keine Hex-Zahl) → `false`.
pub fn is_random_mac(mac: &str) -> bool {
    let _ = mac; // ← löschen, sobald du `mac` benutzt
    false
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests. Nicht ändern – sie sagen dir, ob deine Lösung stimmt.
// Einzeln ausführen: cargo test -p netscan vendor::tests::parse_reads_nmap_format
// ─────────────────────────────────────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;

    const NMAP: &str = "\
# nmap-mac-prefixes (Auszug)

B827EB Raspberry Pi Foundation
3CA62F AVM Audiovisuelles Marketing und Computersysteme GmbH
0050C2 IEEE Registration Authority
";

    #[test]
    fn parse_reads_nmap_format() {
        let v = Vendors::parse(NMAP);
        assert_eq!(v.len(), 3, "3 Einträge erwartet (Kommentar und Leerzeile zählen nicht)");
        assert_eq!(v.map.get("B827EB").map(String::as_str), Some("Raspberry Pi Foundation"));
    }

    #[test]
    fn parse_keeps_names_with_spaces() {
        let v = Vendors::parse(NMAP);
        assert_eq!(
            v.map.get("3CA62F").map(String::as_str),
            Some("AVM Audiovisuelles Marketing und Computersysteme GmbH")
        );
    }

    #[test]
    fn parse_stores_keys_uppercase_and_trims_names() {
        let v = Vendors::parse("b827eb   Raspberry Pi Foundation   \n");
        assert_eq!(v.map.get("B827EB").map(String::as_str), Some("Raspberry Pi Foundation"));
    }

    #[test]
    fn parse_skips_broken_lines() {
        let broken = "XYZ\nB827E Zu kurz\nB827EBX Zu lang\nGGGGGG Kein Hex\nB827EB\nB827EB    \n\n";
        let v = Vendors::parse(broken);
        assert_eq!(v.len(), 0, "keine dieser Zeilen ist gültig");
    }

    #[test]
    fn lookup_finds_vendor() {
        let v = Vendors::parse(NMAP);
        assert_eq!(v.lookup("b8:27:eb:12:34:56"), Some("Raspberry Pi Foundation"));
    }

    #[test]
    fn lookup_ignores_case_and_separator() {
        let v = Vendors::parse(NMAP);
        assert_eq!(v.lookup("B8:27:EB:12:34:56"), Some("Raspberry Pi Foundation"));
        assert_eq!(v.lookup("b8-27-eb-12-34-56"), Some("Raspberry Pi Foundation"));
    }

    #[test]
    fn lookup_unknown_or_too_short_is_none() {
        let v = Vendors::parse(NMAP);
        assert_eq!(v.lookup("00:11:22:33:44:55"), None, "unbekannter Hersteller");
        assert_eq!(v.lookup("b8:27"), None, "zu kurz");
        assert_eq!(v.lookup(""), None, "leer");
    }

    #[test]
    fn random_mac_detection() {
        assert!(is_random_mac("02:00:00:00:00:01"));
        assert!(is_random_mac("da:a1:19:00:00:01"));
        assert!(is_random_mac("DA:A1:19:00:00:01"));
        assert!(!is_random_mac("b8:27:eb:00:00:01"));
        assert!(!is_random_mac("00:11:22:33:44:55"));
    }

    #[test]
    fn random_mac_invalid_input_is_false() {
        assert!(!is_random_mac(""));
        assert!(!is_random_mac("zz:11:22:33:44:55"));
    }

    // ── Zusatzaufgabe ⭐⭐ ───────────────────────────────────────────────────────
    // Viele Systeme haben kein nmap, aber `hwdata` mit `/usr/share/hwdata/oui.txt` im
    // IEEE-Format. Erweitere `parse`, damit es BEIDE Formate versteht.
    // Zum Aktivieren die Zeile `#[ignore = …]` löschen.
    //
    // Achtung, Falle: Die Zeile mit „(base 16)“ beginnt AUCH mit 6 Hex-Zeichen und einem
    // Leerzeichen – sie darf keinen falschen Namen wie "(base 16)\t\tRaspberry…" erzeugen.

    const IEEE: &str = "OUI/MA-L                                                    Organization
company_id                                                  Organization
                                                            Address

B8-27-EB   (hex)\t\tRaspberry Pi Foundation
B827EB     (base 16)\t\tRaspberry Pi Foundation
\t\t\t\tMitchell Wood House
\t\t\t\tCaldecote  Cambridgeshire  CB23 7NU
\t\t\t\tGB

3C-A6-2F   (hex)\t\tAVM Audiovisuelles Marketing und Computersysteme GmbH
3CA62F     (base 16)\t\tAVM Audiovisuelles Marketing und Computersysteme GmbH
\t\t\t\tAlt-Moabit 95
\t\t\t\tBerlin    10559
\t\t\t\tDE
";

    #[test]
    #[ignore = "Zusatzaufgabe: IEEE-Format (oui.txt) – zum Aktivieren diese Zeile löschen"]
    fn bonus_parse_reads_ieee_format() {
        let v = Vendors::parse(IEEE);
        assert_eq!(v.len(), 2);
        assert_eq!(v.lookup("b8:27:eb:00:00:01"), Some("Raspberry Pi Foundation"));
        assert_eq!(v.lookup("3c:a6:2f:00:00:01"), Some("AVM Audiovisuelles Marketing und Computersysteme GmbH"));
    }
}
