# netscan – WireGuard auf der Kundenseite (Projekt 1)

Stand: 2026-12-11 · Status: Entwurf, zur Freigabe

## 1. Warum

Ihr richtet Kundennetze ein und braucht einen verschlüsselten Tunnel vom Kunden zu euch, damit
Kundendaten sicher verarbeitet werden. Der Knotenpunkt steht bei euch (feste öffentliche IPs,
Colocation/Cloud) und wird von euch selbst per SSH gepflegt. netscan soll das Einrichten **beim
Kunden** schnell, einheitlich und nachvollziehbar machen.

Beim Kunden endet der Tunnel je nach Kunde verschieden:
- **Hybrid-Server vorhanden** (Debian): Der Tunnel läuft dort. Die nächste Generation bekommt
  Mobilfunk als Ersatzleitung (nicht nachgerüstet); der Tunnel muss einen Leitungswechsel
  überstehen.
- **Kein Hybrid-Server**: Der Tunnel läuft auf dem Router (Projekt 2) oder wird von Hand mit einer
  Datei / einem QR-Code eingerichtet.

netscan läuft **nur auf dem Laptop** des Technikers (Windows oder Linux, App oder Kommandozeile)
und ist ein Werkzeug zum Einrichten, kein Dienst.

## 2. Ziele

1. **Vorlagen**: einmal festlegen, wie ein Kundentunnel aussieht (Knoten, Adressen, Keepalive …).
2. **Kunden**: pro Kunde Tunnel-Adresse, Kundennetz und Ersatz-Netz vergeben und merken.
3. **Hybrid-Server per SSH einrichten**: Vorschau, dann anwenden – WireGuard installieren falls
   nötig, Schlüssel *auf dem Server* erzeugen, Konfiguration schreiben, Dienst dauerhaft starten.
4. **Peer-Block für euren Knoten** fertig zum Kopieren.
5. **Prüfen**: steht der Tunnel (letzter Handshake, Knoten per Ping erreichbar)?
6. **Ohne Hybrid-Server**: Konfiguration als Datei und QR-Code.

## 3. Nicht-Ziele / Anti-Ziele

- Den Knoten verwalten (ihr tragt Peers selbst per SSH ein).
- Router-Schnittstellen, Portverwaltung, WireGuard auf Routern → **Projekt 2** (FRITZ!Box zuerst).
- Die Mobilfunk-Umschaltung konfigurieren (macht Debian selbst).
- netscan auf Servern installieren, Hintergrunddienst, Überwachung rund um die Uhr.
- **Anti-Ziel:** Ein privater Schlüssel eines Hybrid-Servers verlässt den Server. Und: eine
  Änderung am Server ohne vorherige Vorschau und ohne Sicherung der alten Konfiguration.

## 4. Rahmen

- Rust-Workspace wie bisher; Kommandozeile `netscan`, Desktop-App `netscan-gui` (Tauri/Vue).
- Windows und Linux gleichwertig. SSH auf beiden über das mitgelieferte OpenSSH (`ssh`), kein
  eigenes SSH in netscan.
- Englische Oberfläche (wie die App bisher), deutsche Doku.

## 5. Ansätze (entschieden)

| Ansatz | Bewertung |
|---|---|
| **A – vom Laptop per SSH einrichten** | **gewählt**: alles an einer Stelle, auf dem Server nichts zusätzlich, netscan kann selbst prüfen |
| B – netscan auf dem Hybrid-Server | verworfen: muss überall installiert und aktuell gehalten werden; ihr wollt netscan nur auf dem Laptop |
| C – nur Dateien erzeugen | als Rückfallebene enthalten (Kunden ohne Hybrid-Server) |

Topologie (entschieden): Kunde wählt sich bei eurem Knoten ein (feste IP bei euch). Beim Kunden
nur ausgehend → keine Portfreigabe, funktioniert auch mit DS-Lite und Mobilfunk.

## 6. Design

### 6.1 Daten

Datei `netscan/wireguard.toml` im Konfig-Ordner (Linux `~/.config/netscan/`, Windows
`%APPDATA%\netscan\`), Teil von Export/Import.

**Vorlage**
- `name`
- `endpoint` – Knoten `host:port`
- `hub_public_key` – öffentlicher Schlüssel des Knotens
- `tunnel_pool` – Netz für Tunnel-Adressen, z. B. `10.200.0.0/16`; der Knoten hat eine feste
  Adresse darin (`hub_address`)
- `mapped_pool` – Netz für Ersatz-Netze, z. B. `10.100.0.0/16` in /24-Stücken
- `allowed_ips` – was beim Kunden durch den Tunnel geht (mind. `tunnel_pool`, dazu eure Netze)
- `keepalive` – Standard 25 s (hält NAT- und Mobilfunk-Verbindungen offen, verbindet nach
  Leitungswechsel neu)
- optional `mtu`, `dns`; `interface` – Standard `wg0`
- `share_lan` – Kundennetz durch den Tunnel erreichbar machen (ja/nein)

**Kunde**
- `id` (Nummer, eindeutig), `name`, `template`
- `tunnel_address` – z. B. `10.200.0.7/32`, automatisch: nächste freie im Pool
- `lan` – echtes Kundennetz, z. B. `192.168.178.0/24` (aus dem Scan vorgeschlagen)
- `mapped` – Ersatz-Netz, z. B. `10.100.7.0/24`, automatisch
- `device` – `ssh` (Host, Benutzer, Port) oder `manual`
- `public_key` (nach dem Einrichten), `configured_at`, letzter Prüfstatus

### 6.2 Doppelte Kundennetze

Viele Kunden haben dasselbe Netz. Lösung beim Kunden, nicht am Knoten: Der Hybrid-Server
übersetzt das Ersatz-Netz 1:1 auf das echte (nftables `dnat ip prefix to` / NETMAP) und tarnt
Anfragen aus dem Tunnel als eigene (masquerade). Der Router des Kunden braucht dadurch **keine
Route**, und am Knoten zeigt `AllowedIPs = tunnel_address, mapped` eindeutig auf den Kunden.
Nur aktiv mit `share_lan`.

### 6.3 Einrichten per SSH (Hybrid-Server)

Ablauf, in der App als Assistent, in der Kommandozeile als `netscan wg setup KUNDE`:

1. **Verbinden**: `ssh` mit Host/Benutzer/Port aus dem Kunden; Anmeldung über die normalen
   SSH-Schlüssel und den SSH-Agent des Laptops (netscan speichert keine Passwörter). Befehle mit
   `sudo -n`, wenn der Benutzer nicht root ist.
2. **Prüfen**: Debian? `wireguard-tools` und `nftables` vorhanden? Gibt es `wg0` schon?
3. **Vorschau** (immer, `--dry-run` hört hier auf): was installiert, welche Datei geschrieben,
   welche Dienste aktiviert werden; Konfiguration im Klartext ohne privaten Schlüssel.
4. **Anwenden**:
   - fehlende Pakete per `apt-get install -y` (nur nach Bestätigung in Schritt 3)
   - bestehende `/etc/wireguard/wg0.conf` sichern (`wg0.conf.netscan-JJJJMMTT-HHMMSS`)
   - privaten Schlüssel auf dem Server erzeugen, falls keiner da ist (`wg genkey`, Rechte 600),
     öffentlichen zurückholen
   - `wg0.conf` schreiben; mit `share_lan` auch IP-Forwarding (sysctl-Datei) und die
     nftables-Regeln aus 6.2 über `PostUp`/`PreDown`
   - `systemctl enable --now wg-quick@wg0` (bzw. neu starten)
5. **Peer-Block** für den Knoten anzeigen, kopierbar:
   ```
   [Peer]
   # Kunde 7 – Muster GmbH (netscan, 2026-12-11)
   PublicKey = …
   AllowedIPs = 10.200.0.7/32, 10.100.7.0/24
   ```
6. **Prüfen** (auch einzeln: `netscan wg status KUNDE`): `wg show wg0 latest-handshakes` und
   Ping auf `hub_address` vom Server aus. Erst grün, wenn ihr den Peer am Knoten eingetragen habt –
   die App sagt das so.

Rücknahme: `netscan wg undo KUNDE` stellt die letzte Sicherung wieder her.

### 6.4 Ohne Hybrid-Server (Datei / QR-Code)

netscan erzeugt das Schlüsselpaar selbst, zeigt Konfiguration und QR-Code **einmal** an bzw.
speichert sie als `.conf`, und merkt sich nur den öffentlichen Schlüssel. Verloren → neu
erzeugen (neuer Peer-Block). Ohne Hybrid-Server keine Übersetzung aus 6.2; `share_lan` gilt
dann nicht.

### 6.5 Oberfläche

- Neue Ansicht **Tunnels**: Liste der Kunden (Name, Tunnel-Adresse, Gerät, letzter Status),
  Knöpfe *Set up*, *Check*, *Peer block*, *Config / QR*.
- **Vorlagen** in den Einstellungen.
- Assistent für einen neuen Kunden: Vorlage → Name, Kundennetz (vorgeschlagen aus dem aktuellen
  Scan) → Gerät (SSH oder Datei) → Vorschau → Anwenden → Peer-Block.

### 6.6 Kommandozeile

```
netscan wg template list|add|edit|remove
netscan wg customer list|add|edit|remove
netscan wg setup KUNDE [--dry-run] [--yes]
netscan wg status KUNDE
netscan wg peer KUNDE
netscan wg config KUNDE [-o datei.conf] [--qr]
netscan wg undo KUNDE
```

## 7. Prüfbarkeit

- Rein (Unit-Tests): Adressvergabe, Konfiguration und Peer-Block erzeugen, nftables-Regeln,
  TOML lesen/schreiben, Erkennen doppelter Nummern beim Import.
- SSH-Ablauf gegen einen Debian-Container mit sshd in der CI (Vorschau und Anwenden; WireGuard
  dort ggf. ohne Kernel-Modul – Handshake-Prüfung nur bis „Dienst läuft“).
- Echter Tunnel nur bei euch.

## 8. Dem Umsetzer überlassen

Bibliotheken für Schlüssel (x25519) und QR-Code, Aufbau der Rust-Module, genaue nftables-
Syntax, Form des Assistenten im Detail.

## 9. Entscheidungen von Claude (zum Gegenlesen)

1. SSH über das System-`ssh` (nutzt eure Schlüssel, Agent, `known_hosts`); netscan speichert keine
   Passwörter.
2. Private Schlüssel der Hybrid-Server werden auf dem Server erzeugt und bleiben dort.
3. Doppelte Kundennetze werden auf dem Hybrid-Server übersetzt (6.2), Router braucht keine Route.
4. Keepalive 25 s als Standard (Mobilfunk/NAT).
5. Immer Vorschau und Sicherung vor Änderungen; `undo`.
6. Daten in `wireguard.toml`, mit Export/Import zwischen Laptops austauschbar.

## 10. Offen (eure Antworten nötig)

Siehe Nachricht – Adressschema des Knotens, Umfang des Zugriffs ins Kundennetz, SSH-Benutzer,
gemeinsame Kundenliste.
