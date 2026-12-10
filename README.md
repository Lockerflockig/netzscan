# netscan

Zeigt alle Geräte im gerade verbundenen Netz: IPv4, IPv6, MAC, Hersteller, Name, Antwortzeit. Merkt sich
Geräte pro Netz, markiert neue, blendet bekannte auf Wunsch aus, sucht gezielt nach Geräten, prüft offene
Ports und hebt die letzten 10 Scans auf. Wahlweise im Terminal oder in einer eigenen Desktop-App
([netscan-gui](#desktop-app-optional)).

Rust-Neufassung der Python-Version. Planung und Entscheidungen: [KONZEPT.md](KONZEPT.md).

## Stand

| Schritt | Inhalt | Stand |
|---|---|---|
| 1 | Projektstruktur, Kommandozeile, Installer (`cargo xtask`) | ✅ |
| 2 | `netscan-probe`: ARP-Scan IPv4 | ✅ |
| 3 | Tabelle, Speicherung pro Netz, „NEW“, Ignore-Liste | ✅ |
| 4 | Namen (DNS, mDNS, NetBIOS) | ✅ |
| 5 | Verlauf (10 Scans, einstellbar), `history compare` | ✅ |
| 6 | IPv6 (Echo an alle Knoten, MAC aus der Antwort) | ✅ – nur mit Unit-Tests geprüft, **bitte auf Void testen** |
| 7 | TUI (feste Kopfzeile, Scrollen, Sortieren, Filter, Details) | ✅ |
| 8 | `find`, `watch`, Filter, gespeicherte Filter | ✅ |
| 9 | Alias, Wake-on-LAN, `--json/--format/--stats`, Migration der Python-Daten | ✅ |
| 10 | Port-Check (`netscan ports`, Kategorien), Teil-Scans (`--range`, `--only-new`) | ✅ |
| 11 | Desktop-App (Tauri + Vue): Geräte, Netze, Verlauf, Vergleich, Einstellungen | ✅ – Oberfläche im Demomodus geprüft, **bitte auf echtem Rechner testen** |

## Übungsaufgaben

Gedacht zum Üben, inzwischen gelöst – der Code bleibt mit Erklärungen und Tests als Beispiel stehen:

| Datei | Aufgabe | Test |
|---|---|---|
| [`netscan/src/vendor.rs`](netscan/src/vendor.rs) | Herstellerliste (nmap- und IEEE-Format) einlesen, MAC nachschlagen, Zufalls-MAC erkennen | `cargo test -p netscan vendor` |
| [`netscan/src/history.rs`](netscan/src/history.rs) | `compare`: neu / weg / neue IP | `cargo test -p netscan history` |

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

**Desktop-App (optional):** zusätzlich `npm` (Node.js 20+) und die WebKitGTK-4.1-Entwicklerdateien
(`webkit2gtk-devel` auf Void, `webkit2gtk-4.1` auf Arch, `libwebkit2gtk-4.1-dev` auf Debian/Ubuntu,
`webkit2gtk4.1-devel` auf Fedora). Dann:

```bash
cargo xtask install --gui
```

Das baut die Oberfläche, bettet sie ins Programm ein und installiert `netscan-gui` neben `netscan`, mit
eigenem Startmenü-Eintrag „netscan GUI“. Ein späteres `cargo xtask install` aktualisiert die App mit (nach
Rückfrage). Ohne `--gui` braucht netscan weder Node noch WebKitGTK.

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

### Desktop-App (optional)

`netscan-gui` nutzt dieselben Daten wie `netscan` (Geräte, Aliase, Ignore-Liste, Verlauf, Filter) –
beides lässt sich gemischt verwenden.

- **Seitenleiste** klappt von selbst zu und öffnet sich, wenn die Maus an den linken Rand kommt
  (in den Einstellungen abschaltbar; die Nadel oben hält sie offen). Darin auch der Netzwechsel.
- **Geräte**: Tabelle, Kacheln oder nach Hersteller gruppiert; Filterfeld mit derselben Syntax wie
  `find` (inkl. `@gespeichert`); **Ausblenden**-Menü für offline, ignoriert, neu, Zufalls-MAC,
  ohne Namen und einzelne Hersteller. Detailspalte mit eigenem Namen, Adressen und offenen Ports.
- **Rechtsklick** (oder Kontextmenü-Taste / Shift+F10) auf ein Gerät: Details, Umbenennen, Kopieren,
  **Ports scannen** (alle, nach Kategorie oder eigene Ports), Wake-on-LAN, Hersteller ausblenden,
  Ignorieren.
- **Scan** (F5): der Pfeil daneben öffnet die Optionen – ganzes Netz oder nur ein Bereich, nur neue
  Geräte suchen, Ignorierte einbeziehen, Namen suchen, im Verlauf speichern.
- **Netze**: alle bekannten Netze, umbenennen, Ignorierte gar nicht scannen.
- **Verlauf** pro Netz: Geräte je Scan als Balken, Klick zeigt Änderungen und den damaligen Stand.
- **Vergleich**: zwei beliebige Scans eines Netzes (oder ein frischer Scan gegen einen gespeicherten),
  als eine Liste oder nebeneinander; + neu, − weg, ↔ neue IP.
- **Einstellungen**: Transparenz *aus* / *nur Hintergrund* (Panels bleiben deckend) / *Glas-Panels*
  (durchscheinend, Hintergrund darunter weichgezeichnet), mit Reglern; eigene Port-Kategorien.

Transparenz braucht einen Compositor (KWin, Mutter, Hyprland, Sway, picom …). Das Weichzeichnen
*hinter* dem Fenster übernimmt der Compositor (z. B. KWin-Blur, Hyprland `blur`, picom `--blur`);
unter GNOME nur mit Erweiterung. Ohne Compositor bleibt das Fenster einfach deckend.

### Ports und Teil-Scans

```bash
netscan ports nas                          # alle Kategorien (TCP-Verbindungsaufbau, nur im eigenen Netz)
netscan ports 192.168.1.20 -c web,remote   # nur diese Kategorien
netscan ports drucker -p 80,443,9100-9102  # gezielt einzelne Ports
netscan ports --list                       # Kategorien anzeigen
netscan scan --range 192.168.1.100-150     # nur ein Bereich
netscan scan --only-new                    # bekannte Geräte überspringen, nur neue suchen
```

Ein Teil-Scan (`--range`, `--only-new`) fügt nur hinzu: er markiert nichts als offline und landet nicht
im Verlauf. Offene Ports werden beim Gerät gespeichert. Eigene Kategorien (auch in der Desktop-App
bearbeitbar) stehen in `~/.config/netscan/ports.toml`; eine mit dem Namen einer eingebauten ersetzt sie:

```toml
[categories]
kameras = "554, 8000, 8554"
web = "80, 443, 8080"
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

netscan history                    # gespeicherte Scans (die letzten 10)
netscan history show 2             # vorletzten Scan anzeigen
netscan history compare            # Unterschiede zwischen den letzten beiden

netscan migrate                    # Daten der Python-Version anzeigen / übernehmen
```

Daten liegen in `~/.local/state/netscan/` (pro Netz eine Datei, erkannt an der MAC des Routers).
Wie viele Scans pro Netz aufgehoben werden, stellst du in `config.toml` ein (1–200, Standard 10):

```toml
[history]
keep = 30
```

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
   docker compose run --rm netscan test     # nur cargo test
   docker compose down                      # Testgeräte und Netz entfernen (-v: auch alle Daten)
   ```
   Der erste Start dauert ein paar Minuten (Image und Crates laden, kompilieren), danach geht es schnell.

Dein Quellcode ist in den Container eingebunden: Du bearbeitest die Dateien in Windows (z. B. VS Code),
und in der Container-Shell siehst du die Änderung sofort – z. B. mit `cargo test -p netscan vendor`.
`cargo build` direkt unter Windows funktioniert nicht (Linux-Systemaufrufe); rust-analyzer zeigt dort
deshalb Fehler in den Linux-Teilen.

Wichtig: Unter Docker Desktop sieht netscan nur das Testnetz der Container, **nicht dein echtes LAN**.
Für echte Scans brauchst du einen Linux-Rechner.

## Aufbau

```
common/          gemeinsame Typen: Probe-Protokoll, Netz-Typ, Netzinfos aus /proc und /sys
netscan-probe/   ARP- und IPv6-Scan mit cap_net_raw (klein, keine Argumente, gibt Rechte sofort wieder ab)
netscan/         alles andere, ohne Sonderrechte (Namen, Speicher, Filter, TUI in src/tui/)
netscan-gui/     optionale Desktop-App: Vue-Oberfläche (src/), Tauri-Programm (src-tauri/, eigener Workspace)
xtask/           Installer (cargo xtask install | uninstall | check)
docker/          Testumgebung für Docker Desktop
```

## Entwicklung

```bash
cargo test --workspace --no-fail-fast   # alle Tests
cargo clippy --all-targets
cargo fmt
```

Desktop-App (eigener Cargo-Workspace, damit CLI und Docker kein WebKitGTK brauchen):

```bash
cd netscan-gui
npm install
npm run dev          # nur die Oberfläche im Browser, mit Demodaten (http://localhost:5173)
npm test             # Vitest
npm run build        # Typprüfung + dist/
cd src-tauri && cargo run   # echtes Fenster; nutzt den Dev-Server (vorher npm run dev)
cargo test && cargo clippy --all-targets
```

In Debug-Builds (`cargo run`) kann der Probe-Pfad mit `NETSCAN_PROBE=/pfad/zu/netscan-probe` überschrieben
werden. Der Probe braucht dafür selbst die Capability: `sudo setcap cap_net_raw=ep target/debug/netscan-probe`.
