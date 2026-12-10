# netscan: Server-Abnahme + Windows – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** IP-Konflikte, „Erwarten“ (Soll-Ist), freie IPs, Kurztest, Export/Import in CLI und GUI; danach netscan (CLI, TUI, GUI) unter Windows mit Setup über GitHub Actions.

**Architecture:** Neue Logik als eigene Module in der `netscan`-Bibliothek (`conflict.rs`, `expect.rs`, `free.rs`, `export.rs`), CLI-Befehle in `commands.rs`/`cli.rs`, GUI-Befehle in `src-tauri/src/commands.rs` + neue Vue-Ansicht. Windows über `cfg(windows)`-Module hinter den bestehenden Schnittstellen `common::netinfo` und `netscan::probe::run`.

**Tech Stack:** Rust 2024, serde, clap, windows-sys (nur Windows), socket2, Tauri 2 (+ dialog/notification plugins), Vue 3, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-10-netscan-next-design.md`

## Global Constraints

- Datenformate rückwärtskompatibel: jedes neue Feld `#[serde(default)]` (+ `skip_serializing_if` bei leer).
- Linux-Sicherheitsmodell unverändert: nur `netscan-probe` hat `cap_net_raw`.
- Kein Npcap, keine Netzwerkverbindung nach außen, keine Signierung.
- CLI-Texte Englisch (wie bisher), Doku/Kommentare Deutsch.
- Nach jeder Aufgabe: `cargo fmt --all`, `cargo clippy --workspace --all-targets` ohne Warnungen, `cargo test --workspace`; bei GUI-Aufgaben zusätzlich `npx vue-tsc --noEmit`, `npx vitest run`, `cargo clippy`/`cargo test` in `netscan-gui/src-tauri`.
- Keine echten Netzscans in der Cloud-Umgebung.

## Review Focus

1. **Erwartete IP gehört dem eigenen Rechner oder dem Gateway** → `taken`, nie `ok` (Test in Task 2).
2. **Import einer Datei aus einer neueren/kaputten Version** → klare Fehlermeldung, lokale Daten unverändert (Test in Task 4).
3. **Import mit gleichem Alias auf anderem Gerät** → Alias wird nicht doppelt vergeben, Abweichung gemeldet (Test in Task 4).
4. **Konflikt-Antworten derselben MAC mehrfach** (ARP-Wiederholungen) → kein Konflikt (Test in Task 1).
5. **Windows-Netz ohne Gateway / mehrere Adapter (VPN)** → Adapter mit Default-Route gewählt, sonst klare Meldung (Test der Auswahl-Funktion in Task 6).

---

### Task 1: IP-Konflikte

**Files:** Modify `netscan-probe/src/arp.rs` (dedup per (IP, MAC)), Create `netscan/src/conflict.rs`, Modify `netscan/src/scan.rs`, `netscan/src/store.rs`, `netscan/src/filter.rs`, `netscan/src/device.rs`, `netscan/src/table.rs`, `netscan/src/commands.rs`, `netscan/src/lib.rs`.

**Interfaces:**
- Produces: `pub struct Conflict { pub ip: Ipv4Addr, pub macs: Vec<String> }` (Serialize); `pub fn conflicts(hosts: &[Host4]) -> Vec<Conflict>` (IPs mit ≥2 verschiedenen MACs, sortiert); `Outcome.conflicts: Vec<Conflict>`; `Record.conflict: bool`; `Device.conflict: bool`; Filter `is:conflict`.

- [ ] Test `arp::tests::second_mac_for_same_ip_is_reported`: Reply-Handler meldet (ip, macA), (ip, macB), aber (ip, macA) nur einmal.
- [ ] Test `conflict::tests::two_macs_one_ip`: hosts `[.5/aa, .5/bb, .5/aa, .6/cc]` → `[Conflict{ip:.5, macs:[aa,bb]}]`.
- [ ] Implementieren: Probe `seen: HashSet<(Ipv4Addr,[u8;6])>`, Ende-Bedingung zählt IPs. `scan::finish` setzt `conflict` auf Records/Devices dieses Scans (alle anderen `false` bei vollständigem Scan), `Outcome.conflicts`; Tabelle zeigt Hinweis „IP CONFLICT“ in der Notiz-Spalte, Scan-Ausgabe warnt `warning: 192.168.1.5 is used by 2 devices: aa:…, bb:…`.
- [ ] Heuristik (Windows-tauglich, auch Linux): In `finish`, wenn ein bekannter Record mit anderer MAC dieselbe IP hat und im **vorigen** Scan gesehen wurde (`last_seen == st.last_scan`) → ebenfalls Konflikt melden. Test `scan::tests::ip_jumping_between_macs_is_conflict` über die reine Hilfsfunktion `fn jumped(prev: &BTreeMap<String,Record>, last_scan:&str, ip, mac) -> Option<String>`.
- [ ] fmt/clippy/test, commit `IP-Konflikte erkennen`.

### Task 2: Erwarten (Soll-Ist)

**Files:** Create `netscan/src/expect.rs`; Modify `store.rs` (`NetworkStore.expected: Vec<Expected>`), `cli.rs` (`Cmd::Expect`), `commands.rs`, `lib.rs`.

**Interfaces:**
- Produces: `pub struct Expected { pub name: String, pub ip: Ipv4Addr, pub mac: Option<String>, pub note: String, pub created: String, pub done: Option<String> }`; `pub enum Status { Ok{key}, Elsewhere{key, ip}, Taken{key}, Conflict, Missing }` (Serialize, tag "status", lowercase); `pub fn evaluate(e:&Expected, devices:&BTreeMap<String,Record>, last_scan:&str, conflicts:&[Conflict], own_key:Option<&str>, gateway:Option<Ipv4Addr>) -> Status`; `pub fn add(st:&mut NetworkStore, name, ip, mac, note, now) -> Result<()>` (Name eindeutig, IP im Netz, ≤64 Zeichen); `pub fn apply_ok(st:&mut NetworkStore, name:&str, key:&str, now:&str)` (Alias setzen wenn frei, `done`).
- CLI: `netscan expect add NAME IP [--mac M] [--note T]`, `list`, `rm NAME`, `clear`, `check [NAME…] [--wait] [--timeout DUR] [--json]`; Exit 0 alle ok, 1 sonst.

- [ ] Tests in `expect.rs`: `ok_when_ip_matches_online_device`, `ok_requires_mac_if_given`, `elsewhere_when_mac_found_on_other_ip`, `elsewhere_when_exactly_one_new_device_without_mac`, `taken_when_device_older_than_entry`, `taken_for_own_ip_and_gateway`, `conflict_beats_ok`, `missing_when_offline`, `add_rejects_duplicate_name_and_foreign_ip`, `apply_ok_sets_alias_only_if_free`.
- [ ] Implementieren („online“ = `last_seen >= last_scan`; „neu seit Eintrag“ = `first_seen >= created`); `check` scannt einmal (bzw. bei `--wait` alle 10 s bis kein `missing` mehr/Timeout), wendet `apply_ok` an, druckt je Eintrag `✓ ok`, `↔ elsewhere 192.168.1.74 (check the note)`, `✗ taken by …`, `! conflict`, `– missing`.
- [ ] fmt/clippy/test, commit `netscan expect`.

### Task 3: Freie IPs + Kurztest

**Files:** Create `netscan/src/free.rs`; Modify `cli.rs` (`Cmd::Free{all,json}`, `Cmd::Test{target}`), `commands.rs`, `lib.rs`.

**Interfaces:**
- Produces: `pub struct FreeIp { pub ip: Ipv4Addr, pub last_seen: Option<String> }`; `pub fn free(net:&Net4, devices:&BTreeMap<String,Record>, last_scan:&str, own:Ipv4Addr, gateway:Option<Ipv4Addr>, all:bool) -> Vec<FreeIp>` (nie gesehen → `last_seen None`; mit `all` auch offline-bekannte mit ihrem `last_seen`).
- `netscan test X`: Ziel auflösen (`find_key`), Einzel-Teilscan `range=(ip,ip)` ohne Namen, dann `ports::scan` aller Kategorien, `ports::remember`; Ausgabe: reachable yes/no + rtt, MAC/Vendor, offene Ports mit Dienstnamen.

- [ ] Tests: `free::tests::never_seen_only_by_default`, `all_includes_offline_with_last_seen`, `own_and_gateway_never_free`.
- [ ] Implementieren, fmt/clippy/test, commit `netscan free und netscan test`.

### Task 4: Export/Import

**Files:** Create `netscan/src/export.rs`; Modify `cli.rs` (`Cmd::Export{history, network, output}`, `Cmd::Import{file, dry_run}`), `commands.rs`, `config.rs` (pub `filters()` lesen/schreiben: `save_filters(&BTreeMap<String,String>)` ergänzt nur neue Namen), `history.rs` (pub `list_raw(id)`, `insert_raw(id, name, bytes)`), `lib.rs`.

**Interfaces:**
- Produces: `pub const FORMAT: u32 = 1`; `pub struct Bundle { pub format: u32, pub created: String, pub networks: Vec<NetworkStore>, pub filters: BTreeMap<String,String>, pub port_categories: BTreeMap<String,String>, pub history: BTreeMap<String, Vec<(String, serde_json::Value)>> }`; `pub fn build(history:bool, only:Option<&str>) -> Result<Bundle>`; `pub struct Report { pub devices_added, pub devices_merged, pub networks_added: usize, pub filters_added, pub categories_added, pub snapshots_added: usize, pub skipped: Vec<String> }`; `pub fn merge_network(local:&mut NetworkStore, incoming:&NetworkStore, report:&mut Report)` (rein, testbar); `pub fn import(b:&Bundle, dry_run:bool) -> Result<Report>`.
- Merge-Regeln wie Spec 6.5. Alias aus der Datei nur, wenn lokal leer **und** im Netz noch nicht vergeben, sonst `skipped` „alias X for … kept local“. `format > FORMAT` → Fehler `export file is from a newer netscan (format N)`.

- [ ] Tests: `merge_keeps_earliest_first_seen_and_latest_last_seen`, `merge_does_not_overwrite_local_alias`, `merge_skips_alias_taken_by_other_device`, `merge_adds_expected_by_name`, `newer_format_is_rejected`, `roundtrip_build_parse` (mit `XDG_STATE_HOME` in Temp-Ordner wie in `store.rs`-Tests).
- [ ] Implementieren, fmt/clippy/test, commit `Export und Import`.

### Task 5: GUI für Konflikte, Erwarten, Freie IPs, Test, Export/Import, Benachrichtigung

**Files:** Modify `netscan-gui/src-tauri/src/{dto.rs,commands.rs,main.rs}`, `Cargo.toml` (`tauri-plugin-dialog`, `tauri-plugin-notification`), `capabilities/default.json` (`dialog:default`, `notification:default`); Frontend: `src/types.ts`, `src/api.ts`, `src/mock.ts`, `src/state.ts`, `src/deviceMenu.ts`, Create `src/views/ExpectView.vue`, Modify `Sidebar.vue` (Eintrag „Expected“), `NetworksView.vue` (IP-Raster), `DeviceDetail.vue` (Knopf „Test“, Konflikt-Hinweis), `DevicesView.vue` (Konflikt-Badge), `SettingsView.vue` (Export/Import, Auto-Scan-Intervall + Benachrichtigung), `App.vue`.

**Interfaces:**
- Tauri-Befehle: `expected(network:String) -> Vec<ExpectedRow{name, ip, mac, note, created, done, status, matchKey, matchIp}>`, `expect_add(network, name, ip, mac, note)`, `expect_remove(network, name)`, `expect_check(network) -> Vec<ExpectedRow>` (wertet gegen gespeicherten Stand aus, wendet `apply_ok` an), `free_ips(network, all) -> Vec<FreeIp>`, `export_data(path, history)`, `import_data(path, dryRun) -> Report`; `DeviceRow.conflict: bool`; `ScanSummary.conflicts: Vec<Conflict>`.
- Auto-Scan: `settings.autoScan: number` (0 = aus, sonst Sekunden ≥ 30), nach jedem Auto-Scan Benachrichtigung bei `newCount>0` oder neu „ok“ gewordenen Erwartungen.

- [ ] Rust-Tests in `dto.rs`: `expected_rows_carry_status`, `device_row_has_conflict`.
- [ ] Vitest: `logic.test.ts` `expectStatusLabel` für alle 5 Status.
- [ ] Implementieren; Demo-Daten: ein Erwarteter „HV-Server 3“ (elsewhere .74), ein ok, ein Konflikt auf .52.
- [ ] Screenshots (Playwright, Demo-Modus) von Expected, Netz-Raster, Konflikt; prüfen.
- [ ] Alle GUI-Checks, commit `GUI: Erwarten, Konflikte, freie IPs, Test, Export/Import`.

### Task 6: Plattform-Schicht + Windows-Netzinfo

**Files:** `common/Cargo.toml` (`[target.'cfg(windows)'.dependencies] windows-sys` mit Features `Win32_NetworkManagement_IpHelper`, `Win32_Networking_WinSock`, `Win32_Foundation`, `Win32_System_SystemInformation`; `libc` nur `cfg(unix)`), `common/src/netinfo.rs` → `common/src/netinfo/{mod.rs,linux.rs,windows.rs}`; `netscan/src/store.rs`/`config.rs` (Pfade), `scan.rs` (`hostname()`), `names/dns.rs`, `names/mdns.rs` (socket2), `netscan-probe/src/main.rs` (Stub unter Nicht-Linux), `xtask` (Stub-Meldung unter Windows), Workspace-`Cargo.toml` (`socket2`, `windows-sys`).

**Interfaces:**
- `common::netinfo` behält die heutige öffentliche API (`current()`, `normalize_mac`, `arp_cache_mac`, …); Windows-Implementierung liefert dieselben Typen.
- Rein testbar: `fn pick_adapter(adapters:&[Adapter]) -> Option<&Adapter>` (Default-Gateway vorhanden, Status up, IPv4, kein Loopback; bei mehreren: niedrigste Metrik) – Test auf allen Plattformen.
- `store::state_dir()` Windows: `%LOCALAPPDATA%\netscan\state`; `config::path()` Windows: `%APPDATA%\netscan\config.toml`.

- [ ] Test `pick_adapter_prefers_gateway_and_lowest_metric`, `pick_adapter_none_without_gateway`.
- [ ] Umbauen; Linux-Tests bleiben grün. Cross-Check: `cargo check --workspace --target x86_64-pc-windows-gnu` (falls Ziel installierbar), sonst über CI (Task 9).
- [ ] commit `Plattform-Schicht für Windows`.

### Task 7: Windows-Scanner (SendARP)

**Files:** Create `netscan/src/probe/windows.rs` (bzw. `probe_win.rs`), `probe.rs` → `run()` wählt Backend per `cfg`.

**Interfaces:**
- Gleiche Signatur `probe::run(exclude:&[Ipv4Addr], on_event: impl FnMut(&ProbeEvent)->ControlFlow<()>) -> Result<ProbeResult>`; Ereignisse identisch (Net, Host…, Host6 aus Nachbartabelle, Done).
- Rein testbar (alle Plattformen): `fn targets(net:&Net4, own:Ipv4Addr, exclude:&[Ipv4Addr]) -> Vec<Ipv4Addr>`, Worker-Pool `fn parallel<T>(items:Vec<T>, workers:usize, stop:&AtomicBool, f) ` mit Test `parallel_stops_early`.
- `WORKERS = 64`, `SendARP` ist blockierend (~1 s Timeout bei Nichtantwort).

- [ ] Tests `targets_skip_own_and_excluded`, `parallel_stops_early`.
- [ ] Implementieren, commit `Windows-Scanner über SendARP`.

### Task 8: Desktop-App unter Windows

**Files:** `netscan-gui/src-tauri/tauri.conf.json` (bundle aktiv nur für NSIS: `targets:["nsis"]`, `nsis.installMode:"currentUser"`, icons inkl. `icons/icon.ico`, `externalBin` bzw. `resources` für `netscan.exe`), `src-tauri/icons/icon.ico`, `src-tauri/windows/hooks.nsh` (PATH-Eintrag HKCU beim Installieren, Entfernen beim Deinstallieren), `src-tauri/src/main.rs` (Fenster-Effekt Acrylic/Mica per Befehl `set_glass(enabled)` unter Windows), Frontend `state.ts`/`SettingsView.vue` (Hinweis je Plattform).

- [ ] Test (Rust, alle Plattformen): `glass_effect_choice` – Windows 11 → Mica, sonst Acrylic, über reine Funktion `fn effect_for(build:u32)`.
- [ ] commit `Desktop-App: Windows-Setup und Glas-Effekt`.

### Task 9: CI und Release

**Files:** Create `.github/workflows/ci.yml` (push/PR: ubuntu fmt+clippy+test; windows clippy+test für `common`, `netscan`; gui-frontend vue-tsc+vitest+build), `.github/workflows/release.yml` (workflow_dispatch + Tag `v*`: windows-latest baut `netscan.exe` (release), Frontend, `cargo tauri build` bzw. `npx tauri build`, lädt `*-setup.exe` + `netscan-windows-portable.zip` (netscan.exe, netscan-gui.exe, README-windows) als Artefakt hoch).

- [ ] Push; CI-Lauf über `gh api repos/Lockerflockig/netzscan/actions/runs` beobachten; Fehler beheben bis grün.
- [ ] Release-Workflow manuell starten (`gh api -X POST …/actions/workflows/release.yml/dispatches -f ref=claude/nifty-mayer-sraasw`), Artefakte prüfen.
- [ ] commit(s) `CI und Windows-Release`.

### Task 10: Doku

**Files:** `README.md` (neue Befehle, Windows-Abschnitt), `KONZEPT.md` (Abschnitte 15–16), Create `docs/windows.md` (Kurzanleitung für den Kollegen: Download Setup, SmartScreen, Firewall, Erwarten-Ablauf, Export/Import).

- [ ] Schreiben, commit `Doku: Abnahme-Funktionen und Windows`, push.
