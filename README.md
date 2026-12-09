# netscan

Zeigt alle Geräte im gerade verbundenen Netz: IPv4, IPv6, MAC, Hersteller, Name, Antwortzeit. Merkt sich
Geräte pro Netz, markiert neue, blendet bekannte auf Wunsch aus, sucht gezielt nach Geräten und hebt die
letzten 3 Scans auf.

Rust-Neufassung der Python-Version. Planung und Entscheidungen: [KONZEPT.md](KONZEPT.md).

## Stand

| Schritt | Inhalt | Stand |
|---|---|---|
| 1 | Projektstruktur, Kommandozeile, Installer (`cargo xtask`) | ✅ |
| 2 | `netscan-probe`: ARP-Scan IPv4 | ✅ |
| 3 | Tabelle, Speicherung pro Netz, „NEW“, Ignore-Liste | ✅ (Herstellerspalte: von dir gelöst) |
| 4 | Namen (DNS, mDNS, NetBIOS) | ✅ |
| 5 | Verlauf (3 Scans), `history` | ✅ – **`history compare`: deine Aufgabe** |
| 6 | IPv6 (Echo an alle Knoten, MAC aus der Antwort) | ✅ – nur mit Unit-Tests geprüft, **bitte auf Void testen** |
| 7 | TUI (feste Kopfzeile, Scrollen, Sortieren, Filter, Details) | ✅ |
| 8 | `find`, `watch`, Filter, gespeicherte Filter | ✅ – `watch` zeigt Änderungen erst mit deinem `compare` |
| 9 | Alias, Wake-on-LAN, `--json/--format/--stats`, Migration der Python-Daten | ✅ |

## Deine Aufgaben

| Datei | Aufgabe | Test |
|---|---|---|
| [`netscan/src/vendor.rs`](netscan/src/vendor.rs) | Herstellerliste einlesen, MAC nachschlagen, Zufalls-MAC erkennen (⭐) – ✅ erledigt | `cargo test -p netscan vendor` |
| [`netscan/src/history.rs`](netscan/src/history.rs) | Funktion `compare`: neu / weg / neue IP (⭐⭐) | `cargo test -p netscan history` |

Alles, was du ändern sollst, ist mit `TODO(du)` markiert; die Erklärungen stehen direkt im Code.
Die Tests sind fertig – bis deine Lösung steht, sind sie rot. Das Programm läuft trotzdem schon:
`history compare` meldet „No differences“, und `netscan watch` zeigt keine Änderungen an.

Zusatzaufgabe in `vendor.rs`: das zweite Dateiformat (`oui.txt`). Den Test dafür schaltest du frei,
indem du die Zeile `#[ignore = …]` löschst.

## Installation (Linux)

Voraussetzungen: Rust über [rustup](https://rustup.rs) (Distro-Pakete sind teils zu alt), `sudo` oder `doas`,
und `setcap` (Paket `libcap-progs` auf Void, `libcap` auf Arch, `libcap2-bin` auf Debian/Ubuntu,
`sys-libs/libcap` auf Gentoo).

```bash
cargo xtask install
```

Der Installer fragt nach dem Ordner (`/usr/local`, `/opt/netscan`, `~/.local` oder eigener), zeigt jeden
Befehl mit root-Rechten vorher an und richtet ein:

- `netscan` → `<ordner>/bin/`
- `netscan-probe` → `<ordner>/libexec/netscan/` (bei Ordnern im Home: `/usr/local/libexec/netscan/`),
  Besitzer `root:netscan`, Rechte `0750`, Capability `cap_net_raw` – **kein sudo zur Laufzeit**
- Gruppe `netscan` mit dir als Mitglied (danach einmal ab- und wieder anmelden)
- Startmenü-Eintrag und Vervollständigung für bash, fish und zsh (fish/zsh nur, wenn installiert)

```bash
cargo xtask check                 # alles richtig eingerichtet?
cargo xtask install --dry-run     # nur anzeigen, nichts ändern
cargo xtask uninstall             # alles entfernen (deine Scan-Daten bleiben)
```

## Benutzung

### Oberfläche (TUI)

`netscan` ohne Unterbefehl öffnet im Terminal die Oberfläche. Geräte erscheinen, sobald sie antworten;
Namen kommen am Ende des Scans dazu. Leitet man die Ausgabe um (`netscan > datei`, Cron), kommt die
normale Tabelle.

| Taste | Wirkung |
|---|---|
| `↑ ↓` `j k`, `PgUp PgDn`, `Home End` `g G` | bewegen |
| `Enter` | Details (alle IPv6-Adressen, voller Herstellername, zuerst gesehen) |
| `/` | Filter, wirkt beim Tippen; `Enter` behält ihn, `Esc` nimmt die Änderung zurück |
| `Esc` | Filter aufheben |
| `Tab` | nur Treffer zeigen ↔ alle zeigen und Treffer hervorheben |
| `s` | Sortierung: IP → MAC → Hersteller → Name → Antwortzeit → zuerst gesehen |
| `h` / `o` | ignorierte / bekannte, gerade nicht erreichbare Geräte ein- und ausblenden |
| `i` | Gerät auf die Ignore-Liste setzen oder davon entfernen |
| `a` | eigenen Namen (Alias) vergeben; leer = entfernen |
| `w` | Wake-on-LAN-Paket senden |
| `r` | neu scannen |
| `?` | Hilfe |
| `q` | beenden |

### Einmalige Ausgabe

```bash
netscan scan                  # Tabelle
netscan scan --all            # einmal alles zeigen, auch Ignoriertes
netscan scan --sort vendor    # ip | mac | vendor | name | rtt | seen
netscan scan --stats          # dazu eine kurze Statistik
netscan scan --no-names       # schneller, ohne Namensauflösung
netscan scan vendor:apple     # nur passende Geräte (Filter siehe unten)
netscan scan --csv out.csv    # zusätzlich als CSV speichern
netscan scan --json           # JSON statt Tabelle
```

### Suchen und beobachten

```bash
netscan find drucker                       # alle Geräte, auf die „drucker“ passt
netscan find vendor:raspberry --first      # beim ersten Treffer aufhören (schnell)
netscan find mac:b8:27:eb --count 2 --ip-only
netscan find name:nas --format '{ip}\t{label}'   # Felder: ip ip6 mac vendor name alias label ms first_seen note
netscan find name:nas --json
netscan find handy --wait --timeout 10m    # warten, bis das Gerät auftaucht
netscan find handy --wait-gone             # warten, bis es verschwindet
netscan watch --interval 60 is:new         # alle 60 s scannen und Änderungen zeigen
```

`find` liest nur: es speichert nichts und durchsucht auch Geräte auf der Ignore-Liste (außer mit
`--respect-ignore`). Exit-Code 0 = gefunden, 1 = nicht gefunden, 2 = falsche Bedienung – praktisch in
Skripten: `netscan find drucker --first && echo da`.

**Filter** (Groß-/Kleinschreibung egal, mehrere Wörter = UND, `-` oder `!` davor = NICHT, `*` = Platzhalter):

| Wort | Beispiel |
|---|---|
| ohne Präfix | `pi` – sucht in Name, eigenem Name, Hersteller, IP und MAC |
| `name:` `vendor:` `alias:` | `name:drucker`, `vendor:*phone*` |
| `ip:` | `ip:192.168.1.50`, `ip:192.168.1.50-99`, `ip:192.168.1.0/28` |
| `mac:` | `mac:b8:27:eb` (Anfang der MAC) |
| `is:` | `new`, `random-mac`, `ipv6`, `ipv6-only`, `offline`, `ignored`, `own`, `gateway`, `named` |

Häufige Filter speicherst du in `~/.config/netscan/config.toml` und rufst sie mit `@name` auf
(`netscan find @pis`, in der TUI genauso):

```toml
[filters]
pis = "vendor:raspberry"
drucker = "name:*drucker* -is:offline"
```

### Verwalten

```bash
netscan alias set 192.168.1.20 "Drucker Flur"   # eigener Name (IP, MAC oder bisheriger Alias)
netscan alias rm "Drucker Flur"
netscan alias list

netscan wol "Drucker Flur"         # Wake-on-LAN (MAC, IP oder Alias eines bekannten Geräts)

netscan ignore add --all-current   # alle jetzt gefundenen Geräte ausblenden
netscan ignore add 192.168.1.20    # ein Gerät ausblenden (IP, MAC oder Alias)
netscan ignore rm 192.168.1.20
netscan ignore list
netscan ignore skip on             # Ignorierte gar nicht mehr scannen (off = wieder scannen)
netscan ignore clear

netscan net list                   # bekannte Netze
netscan net rename Zuhause         # dem aktuellen Netz einen Namen geben

netscan history                    # gespeicherte Scans
netscan history show 2             # vorletzten Scan anzeigen
netscan history compare            # Unterschiede zwischen den letzten beiden

netscan migrate                    # Daten der Python-Version anzeigen / übernehmen
```

Daten liegen in `~/.local/state/netscan/` (pro Netz eine Datei, erkannt an der MAC des Routers).

**Alte Daten der Python-Version** (`known-….json`, `ignored-….json` im selben Ordner) werden beim ersten
Scan eines Netzes automatisch übernommen, wenn genau eine alte Datei zum Subnetz passt; danach heißen
sie `….migrated`. Passt keine oder mehrere, zeigt `netscan migrate` die Kandidaten und
`netscan migrate NAME` übernimmt eine davon ins aktuelle Netz. Der alte Verlauf wird nicht übernommen.

## Testen unter Windows (Docker Desktop)

Das Programm ist reines Linux. Unter Windows baust und testest du es in einem Container – der Ordner
[`docker/`](docker/) bringt alles mit: Rust, einen normalen Benutzer `tester` und ein kleines Testnetz mit
drei Geräten (`drucker`, `nas`, `tv`).

1. [Docker Desktop](https://www.docker.com/products/docker-desktop/) (WSL-2-Backend) und Git installieren.
2. Klonen – die Datei `.gitattributes` sorgt dafür, dass die Skripte Linux-Zeilenenden behalten:
   ```powershell
   git clone https://github.com/Lockerflockig/netzscan.git
   cd netzscan\docker
   ```
3. Starten:
   ```powershell
   docker compose run --rm netscan          # installiert netscan und öffnet eine Shell als tester
   docker compose run --rm netscan demo     # installiert und führt ein paar Befehle vor
   docker compose run --rm netscan test     # nur cargo test (für deine Aufgaben)
   docker compose down                      # Testgeräte und Netz entfernen (-v: auch alle Daten)
   ```
   Der erste Start dauert ein paar Minuten (Image und Crates laden, kompilieren), danach geht es schnell.

Dein Quellcode ist in den Container eingebunden: Du bearbeitest die Dateien in Windows (z. B. VS Code),
und in der Container-Shell siehst du die Änderung sofort – z. B. mit `cargo test -p netscan vendor`.
`cargo build` direkt unter Windows funktioniert nicht (Linux-Systemaufrufe); rust-analyzer zeigt dort
deshalb Fehler in den Linux-Teilen. Deine beiden Aufgaben-Dateien sind davon nicht betroffen.

Wichtig: Unter Docker Desktop sieht netscan nur das Testnetz der Container, **nicht dein echtes LAN**.
Für echte Scans brauchst du einen Linux-Rechner.

## Aufbau

```
common/          gemeinsame Typen: Probe-Protokoll, Netz-Typ, Netzinfos aus /proc und /sys
netscan-probe/   ARP- und IPv6-Scan mit cap_net_raw (klein, keine Argumente, gibt Rechte sofort wieder ab)
netscan/         alles andere, ohne Sonderrechte (Namen, Speicher, Filter, TUI in src/tui/)
xtask/           Installer (cargo xtask install | uninstall | check)
docker/          Testumgebung für Docker Desktop
```

## Entwicklung

```bash
cargo test --workspace --no-fail-fast   # alle Tests (deine Aufgaben sind bis zur Lösung rot)
cargo clippy --all-targets
cargo fmt
```

In Debug-Builds (`cargo run`) kann der Probe-Pfad mit `NETSCAN_PROBE=/pfad/zu/netscan-probe` überschrieben
werden. Der Probe braucht dafür selbst die Capability: `sudo setcap cap_net_raw=ep target/debug/netscan-probe`.
