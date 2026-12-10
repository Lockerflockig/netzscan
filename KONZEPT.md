# netscan (Rust) – Konzept

Stand: 2026-12-08 · Nachfolger der Python-Version (`netscan-void-install.sh`)

## 1. Ziel und Rahmen

netscan zeigt alle Geräte im gerade verbundenen Netz: IPv4, IPv6, MAC, Hersteller, Name,
Antwortzeit. Es merkt sich Geräte pro Netz, markiert neue, kann Bekannte ausblenden,
hält einen kurzen Verlauf und kann gezielt nach Geräten suchen.

- Läuft **nur im Vordergrund**: Terminal-Oberfläche (TUI) oder einmalige Ausgabe. Kein Dienst.
- Ohne Netz: Meldung „Keine Netzverbindung“ und Ende, kein Warten.
- Gedacht für einen Benutzer, Rechte aber über die **Gruppe `netscan`**, damit
  weitere Benutzer jederzeit möglich sind.
- Ziel-Distros: Void (runit), Arch, Debian/Ubuntu, Gentoo. Keine Laufzeit-Abhängigkeiten
  (kein nmap, ping, iproute2, nbtscan, sudo).

## 2. Entscheidungen

| Thema | Entscheidung |
|---|---|
| Sprache | Rust, ohne async (Threads statt tokio) |
| Rechte | `netscan-probe` mit `cap_net_raw`, Datei `root:netscan 0750`; kein sudo/doas |
| Installation | Rust-Installer `cargo xtask install`, fragt den Installationsordner ab |
| Start | nur Vordergrund; Startmenü-Eintrag über `.desktop`-Datei, kein Dienst, kein Autostart |
| Kommandozeile | Unterbefehle (`netscan find …`); ohne Unterbefehl startet die TUI |
| Suche | `find` übergeht die Ignore-Liste standardmäßig (`--respect-ignore` schaltet um) |
| Netz-Erkennung | MAC-Adresse des Gateways; Ersatz, wenn keine vorhanden: Subnetz |
| Eigene Teile (Nutzer) | Hersteller-Suche (`vendor.rs`), Scan-Vergleich (`history.rs`, Funktion `compare`) |
| Testen unter Windows | Docker Desktop: `docker/compose.yaml` mit Testnetz und drei Zielgeräten |

## 3. Architektur

```
┌──────────────────────────────┐   JSON-Zeilen (stdout)   ┌─────────────────────────┐
│ netscan  (normaler Benutzer) │ ◄─────────────────────── │ netscan-probe           │
│ TUI, CLI, Namen, Speicherung │ ───────────────────────► │ cap_net_raw, sonst nix  │
│ Verlauf, Filter, Export, WoL │   Ausschlussliste (stdin)│ ARP-Scan, ICMPv6/NDP    │
└──────────────────────────────┘                          └─────────────────────────┘
```

- **netscan-probe** ist klein und liest keine Konfiguration, kein `$HOME`, keine Umgebungsvariablen.
  Es ermittelt Schnittstelle und Netz selbst (Netlink) und scannt nur das eigene Netz
  (Grenze /22, größere Netze → eigenes /24).
- **netscan** löst Namen ohne Sonderrechte auf (DNS über den System-Resolver, mDNS als
  Unicast-Antwort, NetBIOS über UDP 137) und verarbeitet alles Weitere.
- Der Pfad zu `netscan-probe` wird beim Bauen fest eingetragen (`env!`), der Installer setzt ihn.

### Protokoll Probe → netscan (eine JSON-Zeile pro Ereignis, sofort ausgegeben)

```json
{"type":"net","dev":"wlan0","ip":"192.168.178.20","mac":"…","cidr":"192.168.178.20/24","net":"192.168.178.0/24","gateway":"192.168.178.1","gateway_mac":"…","note":""}
{"type":"host","ip":"192.168.178.31","mac":"b8:27:eb:…","rtt_ms":1.8}
{"type":"host6","ip6":"fe80::…","mac":"b8:27:eb:…","router":false}
{"type":"done","skipped":3}
{"type":"error","msg":"Keine Netzverbindung"}
```

Ergebnisse kommen live. Davon profitieren die TUI (Geräte erscheinen nach und nach) und
`find --first` (früher Abbruch). Stdin: optionale JSON-Liste auszuschließender IPv4-Adressen,
streng geprüft wie bisher (nur Adressen im gescannten Netz, max. 4096).

## 4. Ordnerstruktur

```
netscan/
├── Cargo.toml                 # Workspace
├── KONZEPT.md
├── README.md
├── common/                    # gemeinsame Typen + Probe-Protokoll
│   └── src/lib.rs
├── netscan-probe/
│   └── src/ main.rs  netinfo.rs  arp.rs  ndp.rs
├── netscan/
│   └── src/ main.rs  cli.rs  scan.rs  store.rs  history.rs  vendor.rs
│            filter.rs  export.rs  wol.rs  sanitize.rs
│            names/ mod.rs  dns.rs  mdns.rs  netbios.rs
│            tui/   mod.rs  table.rs  detail.rs  input.rs
│            lib.rs  ports.rs      # Bibliothek, auch für die Desktop-App
├── netscan-gui/               # optional: Desktop-App (eigener Cargo-Workspace)
│   ├── src/                   # Vue 3 + TypeScript (Ansichten, Kontextmenü, Demodaten)
│   └── src-tauri/src/         # main.rs  commands.rs  dto.rs
└── xtask/
    ├── src/main.rs            # install, uninstall, check
    └── templates/netscan.desktop  netscan-gui.desktop
```

## 5. Kommandozeile

```
netscan                                   TUI im Terminal, sonst Tabelle (Pipe/Cron)
netscan scan [--all] [--csv FILE] [--json] [--sort KEY] [--stats] [--no-names] [FILTER…]
netscan find FILTER… [--first | --count N] [--ip-only] [--format TPL]
                     [--wait [--timeout DAUER] | --wait-gone] [--respect-ignore]
netscan watch [--interval SEK] [FILTER…]  einfache Wiederholung ohne TUI
netscan ignore add [--all-current] [IP|MAC…] | rm IP|MAC | clear | list | skip on|off
netscan alias set IP|MAC NAME | rm IP|MAC | list
netscan net list | rename NAME            Netze verwalten (Anzeigename)
netscan history list | show N | compare [A B]
netscan wol IP|MAC|ALIAS
netscan migrate [NAME]                    Daten der Python-Version übernehmen
netscan ports IP|MAC|ALIAS [-c KAT,…] [-p PORTS] | --list   offene TCP-Ports (nur eigenes Netz)
netscan scan --range ERSTE-LETZTE | --only-new             Teil-Scan (kein offline, kein Verlauf)
netscan completions bash|zsh|fish
```

Exit-Codes: 0 = OK bzw. gefunden, 1 = nicht gefunden bzw. Fehler, 2 = falsche Bedienung.

## 6. Filter und Suche

| Kriterium | Beispiel | sofort bekannt? |
|---|---|---|
| ohne Präfix | `pi` (sucht in Name, Alias, Hersteller) | teils |
| `name:` | `name:drucker` | nein (Namensauflösung) |
| `vendor:` | `vendor:raspberry` | ja |
| `alias:` | `alias:büro` | ja |
| `ip:` | `ip:192.168.1.50-99`, `ip:192.168.1.0/28` | ja |
| `mac:` | `mac:b8:27:eb` (Präfix) | ja |
| `is:` | `is:new`, `is:random-mac`, `is:ipv6-only`, `is:offline`, `is:ignored` | ja |

- Groß-/Kleinschreibung egal, Teilwörter, `*` als Platzhalter, mehrere Kriterien = UND,
  `-` davor = NICHT. Keine regulären Ausdrücke.
- Erst günstige Kriterien prüfen; Namen nur auflösen, wenn der Filter sie braucht.
- „Erster Treffer“ = erstes antwortendes Gerät; bei `--first` Hinweis, dass nicht weitergesucht wurde.
- Gespeicherte Filter in `config.toml`: `[filters] pis = "vendor:raspberry"`, Aufruf `netscan find @pis`.
- TUI: `/` öffnet den Filter live, `Tab` wechselt zwischen „nur Treffer“ und „hervorheben“.

## 7. Funktionen und Reihenfolge

| Schritt | Inhalt | Wer |
|---|---|---|
| 1 | Workspace, gemeinsame Typen, CLI-Gerüst (clap), `xtask install/uninstall/check` | Claude |
| 2 | Probe: Netlink (Route, Adresse, Gateway-MAC), ARP-Scan IPv4, JSON-Zeilen | Claude |
| 3 | Tabelle (nicht-TUI), Hersteller-Suche, Speicherung, „NEU“, Ignore-Liste | **Nutzer: vendor.rs**, Rest Claude |
| 4 | Namen: DNS, mDNS, NetBIOS; Steuerzeichen filtern | Claude |
| 5 | Verlauf (10 Scans pro Netz, `[history] keep`), `history compare` | **Nutzer: compare()**, Rest Claude |
| 6 | IPv6: Multicast-Echo mit vollem Zeitfenster, NDP mit Zustandsfilter | Claude |
| 7 | TUI: feste Kopfzeile, Scrollen, Sortieren, Detailansicht, Tasten für ignore/alias | Claude |
| 8 | Filter, `find` (inkl. `--first/--wait`), `watch` | Claude (Filter-Parser evtl. Nutzer) |
| 9 | Alias, `wol`, `--json`, `--format`, `--stats`, CSV, Completions, Migration der Python-Daten | Claude |

**Stand (2026-12-09):** Alle Schritte 1–9 sind umgesetzt, die Übungsaufgaben ebenfalls
(`vendor.rs` vom Nutzer, `compare` und das `oui.txt`-Format zuletzt von Claude; gegen die echte
IEEE-Liste mit gut 32 000 Einträgen geprüft). Getestet im Docker-Testnetz: Installer,
Scan, Namen (DNS; mDNS und NetBIOS gegen nachgebaute Antworten), Ignore-Liste, Verlauf, alle Filter,
`find` mit allen Optionen und Exit-Codes, `watch`, Alias, Wake-on-LAN, gespeicherte Filter,
automatische Migration und die TUI (über ein Pseudo-Terminal). **Nicht getestet:** IPv6 (der Kernel der
Cloud-Umgebung hat kein IPv6, nur Unit-Tests für Pakete bauen/zerlegen), echtes WLAN/LAN mit vielen
Geräten, Docker Desktop unter Windows.

Abweichungen vom ursprünglichen Plan:
- Kein pnet/netlink-Crate: Pakete und Sockets direkt über `libc` (weniger Abhängigkeiten).
- IPv6 nur per Echo an `ff02::1` (Antworten liefern IP und MAC); NDP-Tabelle wird nicht gelesen.
- `find` ist rein lesend (speichert weder Geräte noch Verlauf); `watch` speichert Geräte, aber keinen Verlauf.
- In der TUI wirken `i`/`a` erst, wenn der Scan fertig ist (sonst überschneiden sie sich mit dem Speichern).

**Nachtrag (2026-12-10):** Port-Check per TCP (`netscan ports`, Kategorien, eigene in `ports.toml`),
Teil-Scans (`--range`, `--only-new`), Verlauf auf 10 Scans (einstellbar) und die optionale Desktop-App
(Abschnitt 15).
Port-Check: 64 Verbindungen gleichzeitig, 400 ms je Port. Ports ohne jede Antwort bekommen eine
zweite, ruhigere Runde (16 gleichzeitig, 1,2 s), wenn das Gerät sonst ablehnt und es höchstens
2048 sind – Router mit Scan-Schutz verwerfen bei großen Bereichen sonst auch offene Ports.

Später, optional: Benachrichtigung bei neuem Gerät (nur solange netscan im Vordergrund läuft),
`--update-oui`.

## 8. Datenhaltung

```
~/.config/netscan/config.toml                    Einstellungen, gespeicherte Filter, [history] keep
~/.config/netscan/ports.toml                     eigene Port-Kategorien (CLI und Desktop-App)
~/.local/state/netscan/networks/<netz-id>.json   Geräte, Ignore-Liste, Aliase, Skip-Modus
~/.local/state/netscan/history/<netz-id>/scan-<zeit>.json   letzte 10 Scans ([history] keep)
~/.local/state/netscan/install.json              vom Installer: alle installierten Dateien
```

- **Netz-ID** = MAC des Gateways (z. B. `gw-3c-a6-2f-…`); Ersatz ohne Gateway: Subnetz.
  Anzeigename aus SSID oder `netscan net rename`.
- Pro Gerät (Schlüssel: MAC, ohne MAC: IP): erste/letzte Sichtung, IPs, Namen, Alias, ignoriert.
- Speichern immer **atomar** (temporäre Datei + `rename`) und mit **Dateisperre**
  (`File::lock`), falls zwei netscan gleichzeitig laufen.
- Home-Verzeichnis über `getpwuid()`, nicht über `$HOME`.
- **Migration**: Alte Python-Daten (`~/.local/state/netscan/ignored-*.json`, `known-*.json`,
  `history/`) werden beim ersten Scan in einem Netz übernommen, wenn SSID und Subnetz passen.
  Nur die Hinweis-Spalte wird übersetzt, keine Namen (Review #9).

## 9. Installer (`cargo xtask …`)

```
Wohin soll netscan installiert werden?
  1) /usr/local      (Standard, für alle Benutzer der Gruppe netscan)
  2) /opt/netscan
  3) ~/.local        (nur für dich)
  4) eigener Pfad
Auswahl [1]:
```

`install`:
1. Voraussetzungen prüfen: Rust-Toolchain, `setcap`, `groupadd`/`usermod`. Bei Fehlen Hinweis mit
   Paketname pro Distro (`libcap-progs` Void, `libcap` Arch, `libcap2-bin` Debian/Ubuntu,
   `sys-libs/libcap` Gentoo).
2. Ordner abfragen (oder `--prefix`); bei Update den letzten Ordner vorschlagen.
3. `cargo build --release` mit eingetragenem Probe-Pfad.
4. Gruppe `netscan` anlegen, Benutzer hinzufügen (Hinweis: neu anmelden).
5. `netscan` nach `<prefix>/bin/`.
   `netscan-probe` nach `<prefix>/libexec/netscan/`, **bei Home-Ordnern aber nach
   `/usr/local/libexec/netscan/`**. Besitzer `root:netscan`, Rechte `0750`, `setcap cap_net_raw=ep`.
   Der Installer prüft: Ordner gehört root und ist für andere nicht beschreibbar. Er prüft danach
   mit `getcap`, ob das Dateisystem die Capability gespeichert hat.
6. `.desktop`-Datei mit absolutem Pfad und Standardsymbol `network-workgroup`:
   `/usr/local` und `/opt` → `/usr/local/share/applications/`, Home → `~/.local/share/applications/`.
   Terminal: `Terminal=true`, oder bei gesetztem `$TERMINAL` bzw. auf Nachfrage
   `Exec=<terminal> -e <pfad>/netscan` (für rofi/wofi).
7. PATH prüfen, ggf. Zeile für `.bashrc` vorschlagen.
8. Alte Python-Version erkennen und nach Rückfrage entfernen
   (`/usr/local/bin/netscan`, `/usr/local/sbin/netscan-raw`, `/etc/sudoers.d/netscan`).
9. Alle angelegten Dateien in `install.json` festhalten.
10. Mit `--gui` (oder wenn die App schon installiert ist, nach Rückfrage): `npm` und WebKitGTK 4.1
    (`pkg-config`) prüfen, `npm ci && npm run build`, dann in `netscan-gui/src-tauri`
    `cargo build --release --features custom-protocol` mit demselben Probe-Pfad; `netscan-gui` nach
    `<prefix>/bin/` und `netscan-gui.desktop` (`Terminal=false`) neben `netscan.desktop`.

Jeder Befehl mit root-Rechten wird vorher angezeigt und per `sudo` ausgeführt.
Mit `--dry-run` wird nur angezeigt. Der Installer ist gefahrlos wiederholbar.
`uninstall` entfernt genau die Dateien aus `install.json`; die Gruppe nur nach Rückfrage.
`check` prüft Gruppe, Capability, Pfade und Rechte, ohne etwas zu ändern.

Rust selbst: über rustup installieren (Distro-Pakete teils zu alt, z. B. Debian 12: rustc 1.63).

## 10. Sicherheit (Lehren aus dem Review der Python-Version)

- Probe: nur `cap_net_raw`, keine Argumente außer festen Schaltern, Eingaben streng geprüft,
  keine Konfiguration/Umgebung gelesen, liegt in einem Ordner, der root gehört.
- Alles aus dem Netz (DNS-, mDNS-, NetBIOS-Namen, SSID) wird vor der Ausgabe von
  Steuerzeichen befreit (`sanitize.rs`); CSV-Werte mit `= + - @` am Anfang werden entschärft.
- Atomare Schreibvorgänge, Dateisperre, Zeitlimits bei jeder Netzwerkoperation.
- IPv6-Nachbarn nur übernehmen, wenn sie geantwortet haben oder per IPv4 bekannt sind
  (keine Geister aus `STALE`-Einträgen, Review #1).

## 11. Bibliotheken (Crates)

Tatsächlich verwendet: `clap` (+ `clap_complete`), `serde`, `serde_json`, `toml`, `anyhow`, `chrono`,
`libc` (Sockets, `getnameinfo`, Capabilities), `ratatui` (mit `crossterm`). Statt `pnet`, `netlink-*`,
`dns-lookup` und `csv` kleine eigene Funktionen.

## 12. Eigene Aufgaben (Nutzer)

Jeweils eigene Datei mit `todo!()`-Lücken, Erklärungen im Kommentar und fertigen Tests.
Fertig, wenn `cargo test -p netscan vendor` bzw. `… history` grün ist. **Stand: beide erledigt.**

**`vendor.rs` – Hersteller-Suche (⭐)**
- `Vendors::parse(text: &str) -> Vendors`: nmap-Format `AABBCC Herstellername` einlesen
  (`#`-Zeilen und kaputte Zeilen überspringen) → `HashMap<String, String>`.
- `Vendors::lookup(&self, mac: &str) -> Option<&str>`: `"b8:27:eb:12:34:56"` → `"Raspberry Pi Foundation"`.
- `is_random_mac(mac: &str) -> bool`: Bit 0x02 im ersten Byte.
- Zusatz (⭐⭐): zweites Format `B8-27-EB   (hex)		Hersteller` aus `oui.txt` (hwdata/ieee-data).

**`history.rs` – Scan-Vergleich (⭐⭐)**
- `compare(old: &[Device], new: &[Device]) -> Diff` mit `added`, `gone`, `moved` (gleiches Gerät,
  andere IP). Gerät = MAC, ohne MAC: IP. Reihenfolge im Ergebnis: nach IP sortiert.

## 13. Tests

- Unit-Tests für reine Logik (Hersteller, Vergleich, Filter, Kürzen der Herstellernamen,
  Zerlegen von Paketen aus aufgezeichneten Bytes).
- Integrationstest: isoliertes Docker-Netz mit einigen Zielcontainern, Probe + netscan echt laufen lassen.
  IPv6 ist in der Cloud-Umgebung nicht testbar (Kernel ohne IPv6) → Test auf dem echten Void-Rechner.
- Installer: `--dry-run` auf allen vier Distros, echter Lauf auf Void.

## 14. Offen

- Filter-Parser (`filter.rs`) als dritte eigene Aufgabe? (optional, ⭐⭐)

## 15. Desktop-App (`netscan-gui`, optional)

- **Tauri 2 + Vue 3 + TypeScript**, eigener Cargo-Workspace (`exclude` im Haupt-Workspace): CLI,
  Docker und CI brauchen weder Node noch WebKitGTK.
- Die App nutzt `netscan` als **Bibliothek** (`netscan/src/lib.rs`) – gleiche Speicherung, gleiche
  Dateisperren, gleicher Probe (`cap_net_raw` nur dort). Kein eigenes Datenformat.
- Befehle (`src-tauri/src/commands.rs`): Übersicht, Geräte, Filter, Scan mit Fortschritt über einen
  Kanal und Abbruch, Verlauf, Vergleich zweier Scans, Alias, Ignorieren, Skip-Modus, Umbenennen,
  Wake-on-LAN, Port-Kategorien, Port-Scan mit Abbruch, Infos. Ports nur im eigenen Netz.
- Strenge CSP, nur `core:default`-Rechte plus `dialog:allow-open`/`allow-save` (Export/Import: Datei
  wählen; gelesen und geschrieben wird in Rust) und `notification:default` (automatischer Scan).
  Keine Shell- oder Datei-Plugins.
- Oberfläche: Design „Graphit“, **eckig** (kein Radius), dunkel. Eigene Titelleiste (`decorations: false`, Fenster-
  rechte `allow-minimize`, `allow-toggle-maximize`, `allow-close`, `allow-start-dragging`).
  Seitenleiste eingeklappt unsichtbar, öffnet am linken Rand (10 px).
  Transparenz: aus / nur Hintergrund / Glas-Panels (Milchglas: Tönung + Rauschen, **kein**
  Weichzeichnen dahinter) / durchsichtig (Panels Alpha 0, Textschatten); Textfarben wählbar.
  Alles über CSS-Variablen (`appearanceVars` in `logic.ts`, getestet).
  Einstellungen der Oberfläche im `localStorage`.
- Ohne Tauri (`npm run dev`) läuft die Oberfläche mit Demodaten (`src/mock.ts`) – für Entwicklung und
  Screenshots, ohne echtes Netz.
- Farben für den Vergleich (geprüft gegen den dunklen Hintergrund, alle Paare unterscheidbar):
  neu `#338ced` (+), weg `#e76624` (−), neue IP `#00a888` (↔), immer mit Zeichen und Text.
- **Nicht getestet:** echtes Fenster mit Compositor-Transparenz, echte Scans aus der App (Cloud-Umgebung
  ohne LAN); Oberfläche im Browser und Rust-Befehle per Unit-Test geprüft.

## 16. Abnahme neuer Geräte (Erwarten, Konflikte, freie IPs)

Anlass: vorkonfigurierte Server mit fester IP (Firmennetz 192.168.1.x, ~60 Geräte); die Absprache steht
meist auf einem Zettel und ist oft falsch. Ziel: eintragen, was gelten soll, scannen, Abweichung sehen.

- `expect.rs`: Einträge (`Name`, IP, optional MAC, Notiz, `created`, `done`) im `NetworkStore` des Netzes.
  `evaluate` ist rein (Gerätedaten, `last_scan`, Konflikte, eigener Schlüssel, Gateway → Status):
  Konflikt > MAC-Regel (ok / elsewhere / taken / missing) > Gerät auf der IP (neu → ok, seit mehr als
  24 h vor dem Eintrag bekannt, Router oder dieser Rechner → taken) > genau ein neues Gerät woanders →
  elsewhere (Zahlendreher) > missing. Beim ersten `ok` wird der Name einmal als Alias gesetzt, wenn frei.
- `conflict.rs`: mehrere MACs für eine IP im selben Scan (der Probe meldet jetzt jedes neue IP/MAC-Paar,
  `arp::Replies`) und IP-Sprung zwischen zwei MACs gegenüber dem letzten Scan. Als `Record.conflict`
  gespeichert (nur volle Scans setzen es zurück), Filter `is:conflict`.
- `free.rs`: nie gesehene Adressen; `--all` auch offline. Eigene IP und Gateway nie „frei“.
- `export.rs`: eine JSON-Datei (`format: 1`, neuere Formate werden abgelehnt) mit Netzen, Filtern,
  Port-Kategorien, optional Verlauf. Import führt zusammen: lokale Werte gewinnen, Abweichungen werden
  gemeldet; `last_scan` bleibt lokal (sonst stimmte „online“ nicht). Filter werden in `config.toml`
  eingefügt, Kommentare bleiben erhalten.
- Oberfläche: Ansicht *Expected*, Adress-Raster (/22–/30), *Test* (Ein-Adressen-Scan + alle
  Port-Kategorien), automatischer Scan mit Benachrichtigung, Export/Import in den Einstellungen.

## 17. Windows

- Ziel: Windows 10/11, ein Kollege mit denselben Aufgaben; Adminrechte vorhanden, aber nicht nötig.
- **Scan ohne Npcap**: `SendARP` (IP-Hilfs-API) pro Adresse, 64 Threads (`probe/sendarp.rs`; reine
  Teile `targets`/`parallel` getestet auf allen Plattformen). Kein separater Probe-Prozess – unter
  Windows braucht ARP keine Sonderrechte. IPv6 nur aus der Nachbartabelle (`GetIpNetTable2`), auf
  MACs beschränkt, die per ARP geantwortet haben. Bekannte Grenze: `SendARP` antwortet kurz aus dem
  ARP-Zwischenspeicher, ein eben ausgeschaltetes Gerät kann einen Scan lang „online“ bleiben.
- **Netzinfos** (`common/src/netinfo/windows.rs`): `GetAdaptersAddresses` → `Adapter`; `pick_adapter`
  (rein, getestet) wählt verbunden + Ethernet/WLAN + IPv4 + Gateway, kleinste Metrik. Gateway-MAC aus
  `GetIpNetTable2`, Hostname über `GetComputerNameExW`.
- **Namen**: DNS über `GetNameInfoW` (Winsock einmal gestartet), mDNS-Schnittstelle über `socket2`
  (plattformneutral), NetBIOS unverändert.
- **Pfade**: `%LOCALAPPDATA%\netscan\state`, `%APPDATA%\netscan\config.toml`; `XDG_*` haben Vorrang
  (Tests). Herstellerliste: neben dem Programm, im Einstellungsordner, bei Nmap, dann Linux-Pfade.
- `netscan-probe` und `xtask` sind unter Windows Platzhalter mit Hinweis (`main.rs` → `run.rs`).
- **Setup**: `tauri.windows.conf.json` (nur unter Windows wirksam): NSIS, `currentUser`, legt
  `netscan.exe` (externalBin), `oui.txt` (IEEE, beim Bauen geladen) und `path.ps1` neben
  `netscan-gui.exe`; Hooks tragen den Ordner in den Benutzer-PATH ein/aus (Registry-Wert roh, damit
  `%VARIABLEN%` erhalten bleiben). Dazu eine portable ZIP.
- Kein Fenster-Effekt (Acrylic/Blur) mehr: der würde das ganze Fenster weichzeichnen, gewünscht ist
  klarer Hintergrund. Release-Build ohne Konsolenfenster.
- **Port-Prüfung**: Sockets mit `SIO_TCP_INITIAL_RTO` (keine SYN-Wiederholung), damit ein RST sofort
  „geschlossen“ ergibt statt nach ~1 s Wiederholungen.
- **CI** (`.github/workflows`): Linux fmt/clippy/test, Windows clippy/test + Kurztest der
  Kommandozeile, Oberfläche (vue-tsc, vitest, Build, src-tauri clippy/test), Windows-Setup als Artefakt
  bei jedem Push; Tag (`v0.3.0` oder `0.3.0`) → Release; von Hand (Run workflow + Tag) an ein bestehendes Release hängen. Von Linux aus: `--target x86_64-pc-windows-gnu` für clippy.
- **Nicht getestet**: echter Scan unter Windows (kein Windows-Rechner mit LAN in der Entwicklungsumgebung).
