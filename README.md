# netscan

Zeigt alle Geräte im gerade verbundenen Netz: IP, MAC, Hersteller, Antwortzeit. Merkt sich Geräte pro
Netz, markiert neue, blendet bekannte auf Wunsch aus und hebt die letzten 3 Scans auf.

Rust-Neufassung der Python-Version. Planung und Entscheidungen: [KONZEPT.md](KONZEPT.md).

## Stand

| Schritt | Inhalt | Stand |
|---|---|---|
| 1 | Projektstruktur, Kommandozeile, Installer (`cargo xtask`) | ✅ |
| 2 | `netscan-probe`: ARP-Scan IPv4 | ✅ |
| 3 | Tabelle, Speicherung pro Netz, „NEW“, Ignore-Liste | ✅ – **Herstellerspalte: deine Aufgabe** |
| 4 | Namen (DNS, mDNS, NetBIOS) | offen |
| 5 | Verlauf (3 Scans), `history` | ✅ – **`history compare`: deine Aufgabe** |
| 6 | IPv6 | offen |
| 7 | TUI (feste Kopfzeile, Scrollen …) | offen |
| 8 | `find`, `watch`, Filter | offen |
| 9 | Alias, Wake-on-LAN, Migration der Python-Daten | offen |

## Deine Aufgaben

| Datei | Aufgabe | Test |
|---|---|---|
| [`netscan/src/vendor.rs`](netscan/src/vendor.rs) | Herstellerliste einlesen, MAC nachschlagen, Zufalls-MAC erkennen (⭐) | `cargo test -p netscan vendor` |
| [`netscan/src/history.rs`](netscan/src/history.rs) | Funktion `compare`: neu / weg / neue IP (⭐⭐) | `cargo test -p netscan history` |

Alles, was du ändern sollst, ist mit `TODO(du)` markiert; die Erklärungen stehen direkt im Code.
Die Tests sind fertig – bis deine Lösung steht, sind sie rot. Das Programm läuft trotzdem schon:
die Spalte „Vendor“ bleibt leer und `history compare` meldet „No differences“.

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

```bash
netscan                       # scannen (später: TUI)
netscan scan --all            # einmal alles zeigen, auch Ignoriertes
netscan scan --csv out.csv    # zusätzlich als CSV speichern
netscan scan --json           # JSON statt Tabelle

netscan ignore add --all-current   # alle jetzt gefundenen Geräte ausblenden
netscan ignore add 192.168.1.20    # ein Gerät ausblenden (IP oder MAC)
netscan ignore rm 192.168.1.20
netscan ignore list
netscan ignore skip on             # Ignorierte gar nicht mehr scannen (off = wieder scannen)
netscan ignore clear

netscan net list                   # bekannte Netze
netscan net rename Zuhause         # dem aktuellen Netz einen Namen geben

netscan history                    # gespeicherte Scans
netscan history show 2             # vorletzten Scan anzeigen
netscan history compare            # Unterschiede zwischen den letzten beiden
```

Daten liegen in `~/.local/state/netscan/` (pro Netz eine Datei, erkannt an der MAC des Routers).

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
netscan-probe/   ARP-Scan mit cap_net_raw (klein, keine Argumente, gibt Rechte sofort wieder ab)
netscan/         alles andere, ohne Sonderrechte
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
