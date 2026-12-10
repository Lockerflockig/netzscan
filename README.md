# netscan

Zeigt alle Geräte im gerade verbundenen Netz: IPv4, IPv6, MAC, Hersteller, Name, Antwortzeit. Merkt sich
Geräte pro Netz, markiert neue, blendet bekannte auf Wunsch aus, sucht gezielt nach Geräten, prüft offene
Ports und hebt die letzten 10 Scans auf. Hilft beim Abnehmen neuer Server mit fester IP
([Erwarten](#neue-geräte-abnehmen-erwarten)), meldet IP-Konflikte und zeigt freie Adressen. Wahlweise im
Terminal oder in einer eigenen Desktop-App ([netscan-gui](#desktop-app-optional)); läuft unter Linux und
Windows ([Kurzanleitung Windows](docs/windows.md)).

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
| 12 | Abnahme: `expect`, IP-Konflikte, `free`, `test`, `export`/`import`, Adress-Raster, automatischer Scan | ✅ – Unit-Tests + Demomodus, **bitte im Firmennetz testen** |
| 13 | Windows: Scan per `SendARP`, Setup (pro Benutzer), portable ZIP, CI für Linux und Windows | ✅ – gebaut und per CI geprüft, **bitte auf Windows-Rechner testen** |

## Übungsaufgaben

Gedacht zum Üben, inzwischen gelöst – der Code bleibt mit Erklärungen und Tests als Beispiel stehen:

| Datei | Aufgabe | Test |
|---|---|---|
| [`netscan/src/vendor.rs`](netscan/src/vendor.rs) | Herstellerliste (nmap- und IEEE-Format) einlesen, MAC nachschlagen, Zufalls-MAC erkennen | `cargo test -p netscan vendor` |
| [`netscan/src/history.rs`](netscan/src/history.rs) | `compare`: neu / weg / neue IP | `cargo test -p netscan history` |

## Installation (Windows)

Setup oder portable ZIP aus den [GitHub Actions](https://github.com/Lockerflockig/netzscan/actions)
(Artefakt `netscan-windows` am letzten grünen Lauf) bzw. aus einem Release – Schritt für Schritt in
[docs/windows.md](docs/windows.md). Keine Administratorrechte, kein Npcap nötig.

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

- **Eigene Titelleiste** (verschieben, minimieren, maximieren, schließen) – sie wird mit dem Rest
  durchsichtig.
- **Seitenleiste** ist eingeklappt ganz unsichtbar und erscheint, wenn die Maus den linken
  Fensterrand berührt (in den Einstellungen abschaltbar; die Nadel oben hält sie offen). Darin auch der Netzwechsel.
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
  (Hintergrund klar, Panels wie getöntes Milchglas) / *Durchsichtig* (alles klar, Panels nur noch
  als Rahmen), mit Reglern; **Textfarben** (Text und Nebentext) frei wählbar; eigene Port-Kategorien.

Transparenz braucht unter Linux einen Compositor (KWin, Hyprland, Sway, picom …); ohne bleibt das
Fenster deckend. Weichgezeichnet wird bewusst nichts: Das Milchglas ist nur eine Tönung der Panels,
der Desktop dahinter bleibt scharf. Zeichnet der Compositor das ganze Fenster weich, für netscan
abschalten – unter Hyprland z. B. mit einer `windowrule` `noblur` für die Klasse des Fensters
(`hyprctl clients` zeigt sie).

Neu in der App: Ansicht **Erwarten** (siehe unten), **Adress-Raster** unter *Netze* (belegt, offline,
frei, Konflikt; Klick kopiert die Adresse), **Test** im Rechtsklick-Menü und in den Details,
**automatischer Scan** alle 1–15 Minuten mit Systembenachrichtigung, **Export/Import** in den
Einstellungen. Unter Windows scheint der Desktop direkt durch das Fenster.

### Neue Geräte abnehmen (Erwarten)

Für Server mit fester IP, deren Adresse vorher (oft auf einem Zettel) festgelegt wurde: eintragen, was
gelten soll, dann scannen – netscan sagt, ob es stimmt.

```bash
netscan expect add "HV-Server 3" 192.168.1.47 --note "Rack 2"   # Name + erwartete IP
netscan expect add "HV-Server 4" 192.168.1.48 --mac 3c:ec:ef:48:00:04   # mit MAC vom Typenschild
netscan expect list                    # Stand aller Einträge, ohne zu scannen
netscan expect check                   # scannen und vergleichen (Exit-Code 0 = alles wie erwartet)
netscan expect check --wait --timeout 10m   # alle 10 s scannen, bis nichts mehr fehlt
netscan expect rm "HV-Server 3"
netscan expect clear
```

| Ergebnis | Bedeutung |
|---|---|
| ✓ as expected | ein neues Gerät (frühestens 24 h vor dem Eintrag zum ersten Mal gesehen) bzw. das mit der MAC antwortet auf der erwarteten IP; beim ersten Mal bekommt es den Namen als eigenen Namen |
| ↔ found at another IP | das Gerät mit der MAC – ohne MAC: das einzige neue Gerät im Netz – steht auf einer anderen IP: Zettel prüfen (Zahlendreher?) |
| ✗ IP already used | auf der IP antwortet ein Gerät, das schon länger bekannt ist (oder ein anderes als das mit der MAC, der Router, dieser Rechner) |
| ! IP conflict | mehrere Geräte antworten auf der IP |
| – not found yet | noch nichts gefunden |

Dazu passend:

```bash
netscan free                 # freie Adressen (nie gesehen), zusammengefasst: .2-.9, .12, …
netscan free --all           # auch Adressen von Geräten, die gerade offline sind
netscan test 192.168.1.47    # antwortet es, wie schnell, welche Ports sind offen
```

**IP-Konflikte**: Antworten zwei Geräte auf dieselbe IP – oder wechselt eine IP zwischen zwei MACs –,
warnt jeder Scan (`warning: IP is used by 2 devices: …`), die Tabelle zeigt `IP CONFLICT`, und der Filter
`is:conflict` findet sie.

### Export und Import

Für die Arbeit an mehreren Rechnern (auch Linux ↔ Windows):

```bash
netscan export                       # netscan-export-<datum>.json im aktuellen Ordner
netscan export -o daten.json --history --network Firma
netscan import daten.json --dry-run  # nur zeigen, was sich ändern würde
netscan import daten.json
```

Exportiert werden Geräte, eigene Namen, Ignore-Liste, erwartete Geräte, gespeicherte Filter und eigene
Port-Kategorien, mit `--history` auch der Verlauf. Import führt zusammen und überschreibt nichts: bei
abweichenden eigenen Namen bleibt der lokale, die Abweichung wird angezeigt.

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
| `is:` | `new`, `random-mac`, `ipv6`, `ipv6-only`, `offline`, `ignored`, `own`, `gateway`, `named`, `conflict` |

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

Daten liegen in `~/.local/state/netscan/` (Windows: `%LOCALAPPDATA%\netscan\state\`; pro Netz eine Datei,
erkannt an der MAC des Routers), Einstellungen in `~/.config/netscan/` (Windows: `%APPDATA%\netscan\`).
Wie viele Scans pro Netz aufgehoben werden, stellst du in `config.toml` ein (1–200, Standard 10):

```toml
[history]
keep = 30
```

**Alte Daten der Python-Version** (`known-….json`, `ignored-….json` im selben Ordner) werden beim ersten
Scan eines Netzes automatisch übernommen, wenn genau eine alte Datei zum Subnetz passt; danach heißen
sie `….migrated`. Passt keine oder mehrere, zeigt `netscan migrate` die Kandidaten und
`netscan migrate NAME` übernimmt eine davon ins aktuelle Netz. Der alte Verlauf wird nicht übernommen.

## Linux-Version unter Windows testen (Docker Desktop)

netscan läuft auch direkt unter Windows ([docs/windows.md](docs/windows.md)). Die **Linux**-Version
(mit `netscan-probe` und Installer) baust und testest du unter Windows in einem Container – der Ordner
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
`cargo build -p netscan` direkt unter Windows baut die Windows-Version; `netscan-probe` und `xtask` sind
dort nur Platzhalter.

Wichtig: Unter Docker Desktop sieht netscan nur das Testnetz der Container, **nicht dein echtes LAN**.
Für echte Scans brauchst du einen Linux-Rechner.

## Aufbau

```
common/          gemeinsame Typen: Probe-Protokoll, Netz-Typ, Netzinfos (netinfo/linux.rs: /proc, /sys;
                 netinfo/windows.rs: IP-Hilfs-API)
netscan-probe/   Linux: ARP- und IPv6-Scan mit cap_net_raw (klein, keine Argumente, gibt Rechte sofort wieder ab)
netscan/         alles andere, ohne Sonderrechte (Namen, Speicher, Filter, TUI in src/tui/;
                 Windows-Scan per SendARP in src/probe/sendarp.rs)
netscan-gui/     optionale Desktop-App: Vue-Oberfläche (src/), Tauri-Programm (src-tauri/, eigener Workspace)
xtask/           Installer (cargo xtask install | uninstall | check)
docker/          Testumgebung für Docker Desktop
.github/         CI (Linux, Windows, Oberfläche) und Windows-Setup/Release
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

Windows-Version von Linux aus prüfen: `rustup target add x86_64-pc-windows-gnu`, dann
`cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu`. Das Setup baut die CI
(`.github/workflows/windows-build.yml`); lokal unter Windows: `netscan.exe` nach
`netscan-gui/src-tauri/binaries/netscan-x86_64-pc-windows-msvc.exe` und eine Herstellerliste nach
`netscan-gui/src-tauri/resources/oui.txt` legen, dann in `netscan-gui` `npx tauri build`.
