# netscan unter Windows

Kurzanleitung für Windows 10 und 11. Alle Befehle und Filter: [README](../README.md).

## Installieren

1. **Herunterladen:** Auf GitHub unter *Actions* den letzten grünen Lauf von **CI** öffnen und unten das
   Artefakt **netscan-windows** laden (oder, falls vorhanden, das neueste *Release*). Darin:
   - `netscan_…_x64-setup.exe` – das Setup
   - `netscan-windows-portable.zip` – dasselbe ohne Installation
2. **Setup starten.** Administratorrechte sind nicht nötig; installiert wird nur für dich
   (`%LOCALAPPDATA%\netscan`).
3. **SmartScreen:** Meldet Windows „Der Computer wurde durch Windows geschützt“, auf
   **Weitere Informationen → Trotzdem ausführen** klicken. Das Setup ist nicht signiert.
4. Danach gibt es im Startmenü **netscan** (die Desktop-App) und in jedem **neu geöffneten** Terminal den
   Befehl `netscan`.

Portable: ZIP entpacken und `netscan-gui.exe` bzw. `netscan.exe` direkt starten. Die Herstellerliste
`oui.txt` muss neben den Programmen liegen bleiben.

**Firewall:** Fragt Windows beim ersten Scan, ob netscan im Netzwerk kommunizieren darf, *Private
Netzwerke* erlauben. Ohne das fehlen nur die Gerätenamen (mDNS, NetBIOS); IPs und MACs findet netscan
trotzdem.

Gescannt wird mit den Bordmitteln von Windows (eine ARP-Anfrage pro Adresse über `SendARP`): kein Npcap,
keine Adminrechte. Ein /24-Netz dauert etwa 5–10 Sekunden.

## Neue Server abnehmen

Ablauf, wenn ein vorkonfigurierter Server mit fester IP ans Netz kommt und die Adresse auf einem Zettel
steht:

1. **Eintragen**, was laut Zettel gelten soll – in der App unter **Expected** (Name, IP, optional MAC vom
   Typenschild, Notiz) oder im Terminal:
   ```powershell
   netscan expect add "HV-Server 3" 192.168.1.47 --note "Rack 2"
   ```
2. Server einschalten, dann **Check now** – oder **Wait until found**, das scannt alle 15 Sekunden, bis
   er da ist. Im Terminal:
   ```powershell
   netscan expect check --wait --timeout 10m
   ```
3. Ergebnis lesen:
   - **✓ as expected** – passt. Das Gerät bekommt den Namen gleich als eigenen Namen.
   - **↔ found at another IP** – der Server ist da, aber unter einer anderen Adresse. Meist ein
     Zahlendreher auf dem Zettel; die gefundene IP steht daneben.
   - **✗ IP already used** – auf der Adresse antwortet ein anderes, schon länger bekanntes Gerät.
   - **! IP conflict** – zwei Geräte antworten auf dieselbe Adresse. Sofort klären.
   - **– not found yet** – noch nichts gefunden (Kabel, Strom, VLAN?).
4. Zur Sicherheit **Test** (Rechtsklick auf das Gerät oder `netscan test 192.168.1.47`): antwortet es,
   wie schnell, welche Ports sind offen (z. B. 22 ssh, 443 https, 3389 rdp).
5. Danach die Adresse im System eintragen und den Eintrag unter *Expected* entfernen.

**Freie Adresse gesucht?** In der App unter **Networks** zeigt das Adress-Raster belegt / offline / frei;
ein Klick kopiert die Adresse. Im Terminal: `netscan free` (oder `--all`, dann auch Adressen von Geräten,
die gerade aus sind).

Tipp: In den Einstellungen unter **Automatic scan** scannt die App alle paar Minuten und meldet neue
Geräte, gefundene erwartete Geräte und IP-Konflikte als Windows-Benachrichtigung.

## Daten mitnehmen (Export / Import)

In der App unter **Settings → Export and import**, oder:

```powershell
netscan export -o netscan-daten.json          # optional --history für den Verlauf
netscan import netscan-daten.json --dry-run   # erst ansehen
netscan import netscan-daten.json
```

Die Datei funktioniert zwischen Windows und Linux in beide Richtungen. Importieren führt zusammen und
überschreibt nichts.

## Wo liegt was?

| Was | Ort |
|---|---|
| Programme | `%LOCALAPPDATA%\netscan\` (Setup) |
| Geräte, Verlauf, erwartete Geräte | `%LOCALAPPDATA%\netscan\state\` |
| Einstellungen, Filter, Port-Kategorien | `%APPDATA%\netscan\config.toml`, `ports.toml` |

Deinstallieren über *Einstellungen → Apps*; die Daten bleiben dabei erhalten.

## Wenn etwas nicht geht

- **`netscan` wird im Terminal nicht gefunden:** ein neues Terminal öffnen. Hilft das nicht, hat
  PowerShell beim Setup den PATH-Eintrag nicht setzen dürfen (Firmenrichtlinie); dann
  `%LOCALAPPDATA%\netscan` von Hand zum Benutzer-PATH hinzufügen.
- **„No network connection (no default gateway via LAN/Wi-Fi)“:** netscan scannt das Netz der
  Netzwerkkarte mit Standardgateway (bei mehreren die mit der kleinsten Metrik). VPN-Adapter werden
  übersprungen.
- **Keine Hersteller in der Liste:** `oui.txt` fehlt neben `netscan.exe`. Eine eigene Liste kann auch
  unter `%APPDATA%\netscan\oui.txt` liegen.
- **Ein gerade ausgeschaltetes Gerät erscheint noch einmal als online:** Windows beantwortet Anfragen
  kurz aus seinem ARP-Zwischenspeicher. Der nächste Scan stimmt.
