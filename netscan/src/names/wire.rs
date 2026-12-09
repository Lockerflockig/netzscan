//! Kleine Helfer für das DNS-Paketformat, das mDNS und NetBIOS gemeinsam benutzen.
//!
//! Alles hier arbeitet auf Bytes aus dem Netz und muss daher mit beliebigem Unsinn umgehen
//! können: jede Funktion prüft Grenzen und gibt bei kaputten Daten `None` zurück.

/// Kopf einer DNS-Nachricht (12 Bytes).
pub fn header(id: u16, flags: u16, questions: u16) -> Vec<u8> {
    let mut h = Vec::with_capacity(12);
    h.extend_from_slice(&id.to_be_bytes());
    h.extend_from_slice(&flags.to_be_bytes());
    h.extend_from_slice(&questions.to_be_bytes());
    h.extend_from_slice(&[0; 6]); // keine Antworten/Autoritäten/Zusätze
    h
}

/// Hängt einen Namen aus Labels an (`["4","3","2","1","in-addr","arpa"]`).
pub fn put_name(out: &mut Vec<u8>, labels: &[&[u8]]) {
    for l in labels {
        debug_assert!(!l.is_empty() && l.len() < 64);
        out.push(l.len() as u8);
        out.extend_from_slice(l);
    }
    out.push(0);
}

pub fn u16_at(p: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(p.get(at..at + 2)?.try_into().ok()?))
}

/// Liest einen (eventuell komprimierten) Namen ab `at`.
/// Gibt die Labels und die Position direkt hinter dem Namen zurück.
pub fn read_name(p: &[u8], mut at: usize) -> Option<(Vec<Vec<u8>>, usize)> {
    let mut labels = Vec::new();
    let mut end = None; // Position hinter dem Namen im ursprünglichen Datenstrom
    let mut jumps = 0;
    let mut total = 0usize;
    loop {
        let len = *p.get(at)? as usize;
        match len {
            0 => {
                return Some((labels, end.unwrap_or(at + 1)));
            }
            l if l & 0xC0 == 0xC0 => {
                // Zeiger auf einen früheren Namen (Kompression). Gegen Schleifen begrenzen.
                let target = (u16_at(p, at)? & 0x3FFF) as usize;
                if end.is_none() {
                    end = Some(at + 2);
                }
                jumps += 1;
                if jumps > 20 || target >= p.len() {
                    return None;
                }
                at = target;
            }
            l if l < 64 => {
                let label = p.get(at + 1..at + 1 + l)?;
                total += l + 1;
                if total > 255 {
                    return None;
                }
                labels.push(label.to_vec());
                at += 1 + l;
            }
            _ => return None, // reservierte Label-Typen
        }
    }
}

/// Ein Eintrag aus dem Antwortteil.
pub struct Record<'a> {
    pub name: Vec<Vec<u8>>,
    pub rtype: u16,
    /// Startposition der Daten in `packet` (für komprimierte Namen in den Daten).
    pub data_at: usize,
    pub data: &'a [u8],
}

/// Alle Antwort-, Autoritäts- und Zusatzeinträge einer Nachricht (Fragen werden übersprungen).
pub fn records(p: &[u8]) -> Option<Vec<Record<'_>>> {
    let qd = u16_at(p, 4)? as usize;
    let rr = u16_at(p, 6)? as usize + u16_at(p, 8)? as usize + u16_at(p, 10)? as usize;
    let mut at = 12;
    for _ in 0..qd {
        let (_, next) = read_name(p, at)?;
        at = next + 4; // Typ + Klasse
    }
    let mut out = Vec::new();
    for _ in 0..rr.min(256) {
        let (name, next) = read_name(p, at)?;
        let rtype = u16_at(p, next)?;
        let len = u16_at(p, next + 8)? as usize;
        let data_at = next + 10;
        let data = p.get(data_at..data_at + len)?;
        out.push(Record { name, rtype, data_at, data });
        at = data_at + len;
    }
    Some(out)
}

/// Labels zu Text (`laptop.local`); ungültiges UTF-8 wird ersetzt.
pub fn join(labels: &[Vec<u8>]) -> String {
    labels.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect::<Vec<_>>().join(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_roundtrip_and_compression() {
        let mut p = header(7, 0x8400, 1);
        put_name(&mut p, &[b"pi", b"local"]);
        p.extend_from_slice(&[0, 1, 0, 1]);
        let (labels, end) = read_name(&p, 12).unwrap();
        assert_eq!(join(&labels), "pi.local");
        assert_eq!(end, 12 + 10);
        // Zeiger auf Position 12
        let mut q = p.clone();
        q.extend_from_slice(&[0xC0, 12]);
        let (labels, end) = read_name(&q, p.len()).unwrap();
        assert_eq!(join(&labels), "pi.local");
        assert_eq!(end, q.len());
    }

    #[test]
    fn broken_input_is_rejected() {
        assert!(read_name(&[5, b'a'], 0).is_none()); // zu kurz
        assert!(read_name(&[0xC0, 0], 0).is_none()); // Zeiger auf sich selbst
        assert!(read_name(&[0x80], 0).is_none()); // reservierter Typ
        assert!(records(&[0; 5]).is_none());
        let mut p = header(0, 0x8400, 0);
        p[7] = 1; // 1 Antwort angekündigt, aber keine Daten
        assert!(records(&p).is_none());
    }
}
