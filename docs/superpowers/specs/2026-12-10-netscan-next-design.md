# netscan: Server-Abnahme-Funktionen und Windows-Version

Stand: 2026-12-10 · Entschieden im Gespräch mit dem Nutzer; „Vorschlag/Entscheidung Claude“ markiert, was Claude festgelegt hat.

## 1. Warum

Der Nutzer und ein Kollege betreuen ein Firmennetz (`192.168.1.0/24`, ca. 60 Geräte, **nur feste IPs**,
kein DHCP, Scans erlaubt, keine Sicherheitssoftware, die anschlägt). Typische Aufgabe: **Hybridserver
testen, vorkonfigurieren und zuordnen.** Ein zweiter Kollege konfiguriert den Server vor und vergibt die
feste IP; die Absprache kommt **meist auf einem Zettel** und ist oft fehlerhaft. Deshalb wird geprüft, ob
der Server wirklich unter der IP erreichbar ist, und die Adresse dann im System eingetragen.

netscan soll dabei das Absuchen von Hand ersetzen: neue Geräte sofort sehen, mit dem Zettel abgleichen,
Fehler (Zahlendreher, doppelt vergebene IP) erkennen.

Der Kollege arbeitet unter **Windows** (Firmenrechner mit Admin-Rechten), der Nutzer unter Linux und auf
**mehreren Rechnern**. Beide haben dieselben Aufgaben: neue/bestimmte Geräte finden, Netz analysieren.

## 2. Ziele

1. **Erwarten (Soll-Ist-Abgleich):** Name + erwartete IP (optional MAC) eingeben; netscan meldet
   ✓ passt · ↔ neues Gerät unter anderer IP · ✗ IP belegt durch ein anderes Gerät / nicht da.
2. **IP-Konflikte** erkennen: zwei MACs auf einer IP → deutliche Warnung.
3. **Freie IPs** im Netz anzeigen (nie gesehen / lange nicht gesehen).
4. **Kurztest** eines Geräts: erreichbar, Antwortzeit, offene Ports nach Kategorie.
5. **Export/Import** des netscan-Wissens zwischen Rechnern und Betriebssystemen.
6. **Windows-Version** von CLI, TUI und Desktop-App, als **Setup-Datei** zum Weitergeben (+ portable ZIP).

## 3. Nicht-Ziele / Anti-Ziele

- Kein Fremd-Subnetz-Erkennen/Mithören (alle IPs liegen im eigenen Netz) → **kein Npcap**.
- Kein Server, keine Cloud, kein Datenabgleich über das Netz; Daten bleiben auf dem Rechner.
- Kein Bruch der Linux-Sicherheitsarchitektur (Probe mit `cap_net_raw`, Rest ohne Rechte).
- Keine Code-Signierung (Kosten); SmartScreen-Hinweis wird dokumentiert.
- Anti-Ziel: Windows-Port, der Linux verschlechtert oder doppelten Code für Logik erzeugt.

## 4. Rahmen

- Rust-Workspace (edition 2024), GUI als eigener Workspace (Tauri 2 + Vue 3).
- Der Nutzer testet am Ende alles auf Linux, der Kollege auf Windows. Hier (Cloud-Container) gibt es kein
  LAN; Windows wird über **GitHub Actions (windows-latest)** gebaut und getestet.
- Daten-Formate bleiben rückwärtskompatibel (neue Felder mit `serde(default)`).

## 5. Ansätze (entschieden)

| Frage | Gewählt | Verworfen und warum |
|---|---|---|
| Reihenfolge | **Erst Funktionen (Linux), dann Windows** – Port bringt alles mit | Windows zuerst: Kollege hätte nur alten Stand, doppelte Tests |
| Scannen unter Windows | **`SendARP` (iphlpapi), parallel, ohne Treiber, im Prozess** | Npcap: Treiber + Lizenz, bringt hier nichts; WSL: sieht das LAN nicht direkt |
| Weitergabe | **Tauri-NSIS-Setup pro Benutzer (GUI + CLI) via GitHub Actions + portable ZIP** | Nur ZIP: kein Startmenü/PATH |

## 6. Design der Funktionen

### 6.1 IP-Konflikte (Linux vollständig, Windows eingeschränkt)
- Probe (`arp.rs`): Duplikate nicht mehr nur per IP aussortieren, sondern per (IP, MAC). Eine **zweite,
  andere MAC** für eine bereits gemeldete IP wird als `Host` erneut gemeldet.
- netscan (`scan.rs`): mehrere Hosts mit gleicher IP → `Outcome.conflicts: Vec<Conflict{ip, macs}>`.
  Beide Geräte werden gespeichert (Schlüssel = MAC). Store-Record bekommt `conflict: bool` (zuletzt
  gesehener Scan), Filter `is:conflict`.
- Anzeige: Tabelle/TUI/GUI markieren beide Zeilen („IP doppelt“), Scan-Zusammenfassung warnt.
- Windows: `SendARP` liefert nur eine MAC → Konflikt nur erkennbar, wenn dieselbe IP in aufeinander
  folgenden Scans abwechselnd verschiedene MACs hat (Heuristik „IP springt zwischen Geräten“, auch auf
  Linux nützlich). Dokumentiert als Einschränkung.

### 6.2 Erwarten (Soll-Ist)
- Neue Daten im Netz-Store: `expected: Vec<Expected{name, ip, mac: Option, note, created, status}>`.
- CLI:
  - `netscan expect add NAME IP [--mac MAC] [--note TEXT]`
  - `netscan expect list` / `rm NAME` / `clear`
  - `netscan expect check [NAME…] [--wait [--timeout DAUER]]` – scannt (bei `--wait` wiederholt, bis
    alle Einträge ein Ergebnis ≠ „nicht da“ haben) und meldet je Eintrag:
    - **ok**: Gerät unter der erwarteten IP (und, falls MAC angegeben, mit dieser MAC)
    - **elsewhere**: MAC angegeben und unter anderer IP gefunden, oder (ohne MAC) genau ein seit dem
      Anlegen des Eintrags **neues** Gerät unter anderer IP → Hinweis „Zettel prüfen“
    - **taken**: unter der IP antwortet ein Gerät, das vor dem Eintrag schon bekannt war oder eine
      andere MAC hat
    - **conflict**: IP-Konflikt auf der erwarteten IP
    - **missing**: nichts gefunden
  - Exit-Code 0 wenn alle ok, 1 sonst (für Skripte).
- Bei **ok** übernimmt netscan den Namen als Alias (wenn das Gerät noch keinen hat) und markiert den
  Eintrag als erledigt; erledigte Einträge bleiben sichtbar, bis sie entfernt werden.
- GUI: neue Ansicht **„Erwartet“** (Formular Name/IP/MAC oben, Liste mit Status-Symbol, Knopf
  „Prüfen“ / „Warten bis da“), Rechtsklick auf Gerät „Als erwartet abhaken“; Status auch im Gerät.
- Kein Import aus Listen (Zettel) – Eingabe muss schnell sein (Enter im Formular).

### 6.3 Freie IPs
- `netscan free [--all]`: Adressen im Netz ohne bekanntes Gerät; markiert, welche gerade frei sind
  aber früher belegt waren (mit „zuletzt gesehen“). Standard: nur nie gesehene; `--all` beide.
- GUI: in der Netz-Ansicht ein Raster 1–254 (belegt/online, belegt/offline, frei), Klick kopiert die IP.

### 6.4 Kurztest
- `netscan test IP|MAC|ALIAS`: ARP-Antwort (= erreichbar) + Antwortzeit über einen Einzelscan, offene
  Ports aller Kategorien (bestehendes `ports`), Name. Ein Befehl statt drei.
- GUI: Knopf „Testen“ in der Detailspalte und im Kontextmenü (macht Ports + Erreichbarkeit).
- Einzelscan = Scan mit `range` = genau diese IP (existiert bereits als Teil-Scan).

### 6.5 Export/Import
- Format: eine JSON-Datei `netscan-export.json` mit Version, erzeugt von `netscan export [--history]
  [--network ID] [-o FILE]`, eingelesen mit `netscan import FILE [--dry-run]`.
- Inhalt: Netze (Geräte, Aliase, Ignore, Skip, Name, Erwartet), gespeicherte Filter, eigene
  Port-Kategorien, optional Verlauf.
- Import **führt zusammen**: Geräte per Schlüssel; first_seen = früheste, last_seen = späteste;
  Alias/Ignore aus der Datei nur, wenn lokal leer (Konflikte werden gemeldet, nicht überschrieben);
  Filter/Kategorien: lokale gewinnen, neue kommen dazu; Verlauf: fehlende Snapshots dazu, dann auf
  `keep` kürzen. `--dry-run` zeigt nur, was passieren würde.
- GUI: Einstellungen → „Exportieren…“ / „Importieren…“ (Dateidialog über Tauri-Dialog-Plugin).

### 6.6 Benachrichtigung (klein, mit 6.2 verwandt)
- GUI: optionaler Auto-Scan alle N Sekunden, solange die App offen ist; neues Gerät oder erfülltes
  „Erwartet“ → Systembenachrichtigung (Tauri-Notification-Plugin). Aus per Standard.

## 7. Design Windows-Port

### 7.1 Plattform-Schicht
- `common::netinfo` wird zu `common::netinfo::{linux, windows}` hinter derselben API
  (`current()`, Gateway, eigene MAC/IPs, `arp_cache_mac`, SSID optional).
  Windows: `GetAdaptersAddresses` (Adresse, Präfix, Gateway, MAC), `GetIpNetTable2` (Nachbartabelle),
  über das Crate `windows-sys`.
- `netscan::probe` bekommt ein Backend-Konzept: Linux = heutiger Probe-Prozess; Windows =
  **In-Prozess-Scanner** mit gleicher Ereignis-Schnittstelle (`ProbeEvent`), `SendARP` in einem
  Thread-Pool (64 Threads, je Ziel eine Anfrage, Abbruch via Flag), IPv6 passiv aus `GetIpNetTable2`.
  Ausschlussliste/Bereich wie bisher.
- `netscan-probe` und `xtask` bleiben Linux-only (`cfg(target_os = "linux")`, Workspace baut unter
  Windows ohne sie: Probe-Crate kompiliert dort zu einem Stub-`main`, der einen Hinweis ausgibt).
- Pfade: Windows `%APPDATA%\netscan\config.toml`, `ports.toml`; Daten `%LOCALAPPDATA%\netscan\state\`.
  Linux unverändert.
- Namen: DNS-Reverse über `getnameinfo` aus Winsock (windows-sys) bzw. plattformneutral gekapselt;
  mDNS-Multicast-Interface über `socket2::set_multicast_if_v4`; NetBIOS unverändert (UDP).
- Hostname: `GetComputerNameExW` bzw. Linux `/proc/sys/kernel/hostname`.
- Home/Benutzer: unter Windows über Umgebung (`APPDATA`/`LOCALAPPDATA`), `getpwuid` nur Linux.
- Dateisperre `File::lock` und atomares `rename` sind plattformneutral (std).
- Shell-Vervollständigung zusätzlich PowerShell.

### 7.2 Desktop-App unter Windows
- WebView2 (in Windows 10/11 vorhanden; NSIS-Setup lädt es bei Bedarf nach).
- Transparenz: „Nur Hintergrund“ = transparentes Fenster; „Glas-Panels“ = zusätzlich Tauri
  `windowEffects` **Acrylic/Mica** (Windows 11; Windows 10 Acrylic) – kein Compositor-Hinweis nötig.
- Icons `.ico` werden aus dem vorhandenen PNG erzeugt.

### 7.3 Weitergabe
- GitHub Actions Workflow:
  - `ci.yml`: Linux (fmt, clippy, test) + Windows (clippy, test) + GUI-Frontend (vue-tsc, vitest) bei
    jedem Push.
  - `release.yml` (manuell / bei Tag `v*`): baut auf windows-latest das NSIS-Setup (`currentUser`,
    keine Admin-Rechte) mit `netscan-gui.exe` **und** `netscan.exe`, legt `netscan.exe` in den
    Installationsordner und trägt ihn in den Benutzer-PATH ein (NSIS-Hook); dazu
    `netscan-windows-portable.zip`. Artefakte am Workflow-Lauf / Release.
- Kurzanleitung `docs/windows.md` für den Kollegen: Installieren, SmartScreen „Trotzdem ausführen“,
  Firewall-Abfrage beim ersten Namens-Lookup, Erwarten-Workflow, Export/Import.

## 8. Reihenfolge

1. Konflikte (6.1) → 2. Erwarten (6.2) → 3. Freie IPs (6.3) → 4. Kurztest (6.4) → 5. Export/Import (6.5)
→ 6. GUI für 1–5 + Benachrichtigung (6.6) → 7. Plattform-Schicht (7.1) → 8. Windows-Scanner
→ 9. Windows-GUI/Transparenz (7.2) → 10. CI + Release (7.3) → 11. Doku.

## 9. Dem Umsetzer überlassen

- Genaue Texte, Spaltennamen, Tastenkürzel; Aufteilung in Module.
- Thread-Anzahl/Timeouts für `SendARP` (Richtwert 64 Threads, 1 s Timeout je Ziel) – messbar erst auf Windows.
- Darstellung des IP-Rasters.

## 10. Entscheidungen von Claude (zum Gegenlesen)

- Konflikterkennung unter Windows nur heuristisch (kein Npcap).
- „Erwartet“ wird pro Netz gespeichert, erledigte Einträge bleiben bis zum Löschen.
- Import überschreibt nie lokale Aliase/Ignore, sondern meldet Abweichungen.
- Auto-Scan + Benachrichtigung nur in der GUI und standardmäßig aus.
- Release-Artefakte über GitHub Actions statt lokal gebaut; keine Signierung.
- Neue Befehle `expect`, `free`, `test`, `export`, `import`.
