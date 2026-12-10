//! Hersteller aus der MAC-Adresse.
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
    "/usr/share/hwdata/oui.txt",         // IEEE-Format (Paket hwdata)
    "/usr/share/ieee-data/oui.txt",      // IEEE-Format (Debian: ieee-data)
    "/usr/share/misc/oui.txt",
];

/// Wo nach einer Herstellerliste gesucht wird: neben dem Programm (so liefert das
/// Windows-Setup sie mit), im Einstellungsordner, bei Nmap unter Windows, dann [`SYSTEM_FILES`].
fn candidate_files() -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        out.push(dir.join("oui.txt"));
        out.push(dir.join("nmap-mac-prefixes"));
    }
    if let Some(dir) = crate::config::path().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        out.push(dir.join("oui.txt"));
    }
    if cfg!(windows) {
        for var in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(dir) = std::env::var_os(var) {
                out.push(std::path::PathBuf::from(dir).join("Nmap").join("nmap-mac-prefixes"));
            }
        }
    }
    out.extend(SYSTEM_FILES.iter().map(std::path::PathBuf::from));
    out
}

/// Erlaubte Präfixlängen in Hex-Zeichen: MA-L (OUI), MA-M, MA-S – aufsteigend.
const PREFIX_LENS: [usize; 3] = [6, 7, 9];

/// Die eingelesene Herstellerliste: Präfix (6, 7 oder 9 Hex-Zeichen, GROSS) → Herstellername.
#[derive(Debug, Default)]
pub struct Vendors {
    map: HashMap<String, String>,
}

impl Vendors {
    /// Lädt die erste Herstellerliste des Systems, die Einträge liefert. Fertig, nichts zu tun.
    pub fn load_system() -> Vendors {
        for path in candidate_files() {
            if let Ok(text) = std::fs::read_to_string(path) {
                let v = Vendors::parse(&text);
                if !v.is_empty() {
                    return v;
                }
            }
        }
        Vendors::default()
    }

    /// Liest eine Herstellerliste im nmap-Format (`B827EB Name`, auch `0055DA0 Name` / `70B3D5123 Name`) oder im IEEE-Format
    /// (`B8-27-EB   (hex)\t\tName`, Datei `oui.txt`). Kommentare und kaputte Zeilen werden übersprungen.
    pub fn parse(text: &str) -> Vendors {
        // Im IEEE-Format zählen nur die „(hex)“-Zeilen. Die „(base 16)“-Zeile beginnt auch mit
        // 6 Hex-Zeichen und einem Leerzeichen und würde sonst als nmap-Zeile falsch gelesen.
        let ieee = text.contains("(hex)");
        let mut map = HashMap::new();

        for entry in text.lines() {
            let entry = entry.trim();

            if entry.is_empty() || entry.starts_with('#') {
                continue;
            }

            let (oui, vendor) = if ieee {
                // "B8-27-EB   (hex)\t\tRaspberry Pi Foundation"
                let Some((oui, vendor)) = entry.split_once("(hex)") else {
                    continue;
                };
                (oui.trim().replace('-', ""), vendor)
            } else {
                // "B827EB Raspberry Pi Foundation"
                let Some((oui, vendor)) = entry.split_once(' ') else {
                    continue;
                };
                (oui.to_string(), vendor)
            };
            let vendor = vendor.trim();
            // 6 Hex-Zeichen = OUI (MA-L). Neuere nmap-Listen enthalten außerdem kleinere Blöcke mit
            // 7 (MA-M, 28 Bit) und 9 Hex-Zeichen (MA-S, 36 Bit) – zusammen über 13 000 Einträge.
            if !PREFIX_LENS.contains(&oui.len()) || !oui.chars().all(|c| c.is_ascii_hexdigit()) || vendor.is_empty() {
                continue;
            }

            map.insert(oui.to_uppercase(), vendor.to_owned());
        }
        Vendors { map }
    }

    /// Längster passender Präfix gewinnt: ein MA-S-Block (9 Zeichen) liegt in einem OUI, das in der
    /// Liste nur „IEEE Registration Authority“ heißt.
    pub fn lookup(&self, mac: &str) -> Option<&str> {
        let mac = mac.trim();
        let mac = mac.replace(['-', ':'], "").to_ascii_uppercase();
        PREFIX_LENS.iter().rev().find_map(|&n| self.map.get(mac.get(..n)?)).map(String::as_str)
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

pub fn is_random_mac(mac: &str) -> bool {
    let Some(first_byte) = mac.get(..2) else { return false };
    let Ok(first_byte) = u8::from_str_radix(first_byte, 16) else { return false };
    first_byte & 0x02 != 0
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests.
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
    fn longer_prefixes_win() {
        // Auszug aus nmap-mac-prefixes: OUI des Registrars plus MA-M- und MA-S-Blöcke darin.
        let v = Vendors::parse(
            "0055DA Ieee Registration Authority\n0055DA0 Shinko Technos\n\
             70B3D5 Ieee Registration Authority\n70B3D5123 Kleine Firma\n",
        );
        assert_eq!(v.len(), 4);
        assert_eq!(v.lookup("00:55:da:01:02:03"), Some("Shinko Technos"), "MA-M (7 Zeichen)");
        assert_eq!(v.lookup("70:b3:d5:12:3f:ff"), Some("Kleine Firma"), "MA-S (9 Zeichen)");
        assert_eq!(v.lookup("70:b3:d5:99:00:00"), Some("Ieee Registration Authority"), "sonst das OUI");
        assert_eq!(v.lookup("00:55:da"), Some("Ieee Registration Authority"), "kurze MAC: nur das OUI");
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

    // ── IEEE-Format ─────────────────────────────────────────────────────────────
    // Viele Systeme haben kein nmap, aber `hwdata` mit `/usr/share/hwdata/oui.txt` im
    // IEEE-Format. `parse` versteht beide Formate.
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
    fn parse_reads_ieee_format() {
        let v = Vendors::parse(IEEE);
        assert_eq!(v.len(), 2);
        assert_eq!(v.lookup("b8:27:eb:00:00:01"), Some("Raspberry Pi Foundation"));
        assert_eq!(v.lookup("3c:a6:2f:00:00:01"), Some("AVM Audiovisuelles Marketing und Computersysteme GmbH"));
    }
}
