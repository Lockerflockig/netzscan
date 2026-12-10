// Demo-Daten für `npm run dev` im normalen Browser (ohne Tauri) und für Screenshots.
// Gleiche Schnittstelle wie die echte API in api.ts; nichts davon verlässt den Browser.

import type {
  Category,
  Comparison,
  DeviceRow,
  HistoryEntry,
  Info,
  Overview,
  PortEvent,
  PortRequest,
  PortResult,
  ScanEvent,
  ScanRequest,
  ScanSummary,
  SnapshotInfo,
  ExpectedRow,
  FreeIp,
  ImportReport,
} from './types'
import { parsePorts } from './logic'

/** Zeitstempel wie netscan („2026-12-10 09:12“), `min` Minuten vor jetzt. */
function stamp(min: number): string {
  const t = new Date(Date.now() - min * 60000)
  const p = (n: number) => String(n).padStart(2, '0')
  return `${t.getFullYear()}-${p(t.getMonth() + 1)}-${p(t.getDate())} ${p(t.getHours())}:${p(t.getMinutes())}`
}
const NOW = stamp(2)

function dev(p: Partial<DeviceRow> & { ip: string; mac: string }): DeviceRow {
  return {
    key: p.mac,
    ip6: [],
    vendor: '',
    vendorShort: '',
    name: '',
    alias: '',
    firstSeen: stamp(55000),
    lastSeen: NOW,
    online: true,
    ignored: false,
    own: false,
    gateway: false,
    isNew: false,
    randomMac: false,
    rttMs: 2.1,
    openPorts: [],
    portsChecked: '',
    conflict: false,
    ...p,
  }
}

const home: DeviceRow[] = [
  dev({ ip: '192.168.178.1', mac: '3c:a6:2f:1a:08:11', vendor: 'AVM GmbH', name: 'router.lan', gateway: true, rttMs: 0.9, openPorts: [53, 80, 443], portsChecked: stamp(2900) }),
  dev({ ip: '192.168.178.10', mac: '00:11:32:9e:4b:02', vendor: 'Synology Incorporated', name: 'nas', openPorts: [22, 139, 445, 5000], portsChecked: stamp(1300) }),
  dev({ ip: '192.168.178.23', mac: 'b8:27:eb:4d:7a:90', vendor: 'Raspberry Pi Foundation', name: 'raspberrypi', alias: 'pi-hole', isNew: true, firstSeen: NOW, ip6: ['fe80::ba27:ebff:fe4d:7a90'], rttMs: 1.8 }),
  dev({ ip: '192.168.178.31', mac: 'a2:5f:91:0c:3e:77', name: 'macbook-pro', own: true, randomMac: true, rttMs: null }),
  dev({ ip: '192.168.178.40', mac: '8c:79:f5:21:9a:c4', vendor: 'Samsung Electronics Co.,Ltd', name: 'living-room-tv' }),
  dev({ ip: '192.168.178.44', mac: '48:a6:b8:70:1d:5e', vendor: 'Sonos, Inc.', name: 'speaker-kitchen' }),
  dev({ ip: '192.168.178.52', mac: '3c:52:82:4f:a0:13', vendor: 'Hewlett Packard', name: 'printer', conflict: true }),
  dev({ ip: '192.168.178.52', mac: '00:25:90:aa:52:52', vendor: 'Super Micro Computer, Inc.', name: '', alias: '', isNew: true, firstSeen: NOW, conflict: true }),
  dev({ ip: '192.168.178.74', mac: '3c:ec:ef:47:00:03', vendor: 'Super Micro Computer, Inc.', name: 'hv-node-3', isNew: true, firstSeen: NOW, rttMs: 0.6 }),
  dev({ ip: '192.168.178.48', mac: '3c:ec:ef:48:00:04', vendor: 'Super Micro Computer, Inc.', name: 'hv-node-4', alias: 'HV-Server 4', isNew: true, firstSeen: NOW, rttMs: 0.5 }),
  dev({ ip: '192.168.178.61', mac: '24:6f:28:b1:05:e9', vendor: 'Espressif Inc.', name: 'esp-plug-03', isNew: true, firstSeen: NOW }),
  dev({ ip: '192.168.178.77', mac: 'da:14:6e:02:c8:31', name: 'pixel-phone', randomMac: true, lastSeen: NOW }),
  dev({ ip: '192.168.178.80', mac: '8c:8d:28:5a:11:f0', vendor: 'Intel Corporate', name: 'thinkpad', online: false, lastSeen: stamp(2950) }),
  dev({ ip: '192.168.178.91', mac: 'f0:99:b6:3a:72:08', vendor: 'Apple, Inc.', name: 'tablet', online: false, lastSeen: stamp(300) }),
  dev({ ip: '192.168.178.99', mac: '50:c7:bf:11:22:33', vendor: 'TP-LINK TECHNOLOGIES CO.,LTD.', name: 'repeater', ignored: true }),
]

const office: DeviceRow[] = Array.from({ length: 14 }, (_, i) =>
  dev({
    ip: `10.20.0.${i + 2}`,
    mac: `00:1b:21:00:00:${(i + 16).toString(16)}`,
    vendor: i % 3 === 0 ? 'Dell Inc.' : i % 3 === 1 ? 'Intel Corporate' : 'Cisco Systems, Inc',
    name: `ws-${String(i + 1).padStart(2, '0')}`,
    gateway: i === 0,
    online: i % 5 !== 4,
  }),
)

const data: Record<string, DeviceRow[]> = { 'gw-3c-a6-2f-1a-08-11': home, 'gw-00-1b-21-00-00-10': office }

const counts = [7, 8, 8, 9, 7, 9, 9, 8, 9, 8, 9, 11]
const times = [8700, 8000, 7250, 6450, 5640, 4430, 3660, 2260, 1500, 690, 80, 2].map(stamp)

/** Gespeicherte Scans des Heimnetzes, neuester zuerst. */
function homeSnapshots(): SnapshotInfo[] {
  const online = home.filter((d) => d.online || d.ignored)
  return counts
    .map((n, i) => {
      const devices = online.slice(0, Math.min(n, online.length)).map((d) => ({ ...d, isNew: false }))
      // Ein paar echte Unterschiede, damit Verlauf und Vergleich etwas zeigen.
      if (i < 10) {
        devices.splice(devices.findIndex((d) => d.name === 'esp-plug-03'), 1)
        devices.push({ ...home[9], online: true })
      }
      if (i < 11) {
        devices.splice(devices.findIndex((d) => d.name === 'raspberrypi'), 1)
        const phone = devices.find((d) => d.name === 'pixel-phone')
        if (phone) {
          const idx = devices.indexOf(phone)
          devices[idx] = { ...phone, ip: '192.168.178.65' }
        }
      }
      return { index: 0, time: times[i] + ':00', label: 'Home', net: '192.168.178.0/24', dev: 'wlan0', ownIp: '192.168.178.31', gateway: '192.168.178.1', note: i === 7 ? 'aborted after 2.1 s' : '', devices }
    })
    .reverse()
    .map((s, i) => ({ ...s, index: i }))
}

function diff(older: DeviceRow[], newer: DeviceRow[]) {
  const o = new Map(older.map((d) => [d.key, d]))
  const n = new Map(newer.map((d) => [d.key, d]))
  const added = newer.filter((d) => !o.has(d.key))
  const gone = older.filter((d) => !n.has(d.key))
  const moved = newer.filter((d) => o.has(d.key) && o.get(d.key)!.ip !== d.ip).map((d) => ({ before: o.get(d.key)!, after: d }))
  const unchanged = newer.filter((d) => o.has(d.key) && o.get(d.key)!.ip === d.ip)
  return { added, gone, moved, unchanged }
}

let categories: Category[] = [
  { name: 'web', ports: [80, 443, 8000, 8080, 8443, 8888], custom: false },
  { name: 'remote', ports: [22, 23, 3389, 5900], custom: false },
  { name: 'files', ports: [21, 139, 445, 548, 873, 2049], custom: false },
  { name: 'printers', ports: [515, 631, 9100], custom: false },
  { name: 'media', ports: [554, 1935, 7000, 8008, 8009, 8096, 32400], custom: false },
  { name: 'smart-home', ports: [1400, 1883, 6668, 8123, 8883], custom: false },
  { name: 'mail', ports: [25, 110, 143, 465, 587, 993, 995], custom: false },
  { name: 'databases', ports: [3306, 5432, 6379, 9200, 27017], custom: false },
  { name: 'cameras', ports: [554, 8000, 8001, 8002, 8003], custom: true },
]

const SERVICES: Record<number, string> = { 22: 'ssh', 53: 'dns', 80: 'http', 139: 'netbios', 443: 'https', 445: 'smb', 631: 'ipp', 1400: 'sonos', 5000: 'http-alt', 8008: 'cast', 8009: 'cast', 9100: 'jetdirect' }

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))
let expectedList: ExpectedRow[] = [
  { name: 'HV-Server 3', ip: '192.168.178.47', mac: null, note: 'Rack 2, from Jan', created: stamp(30), done: null, status: 'elsewhere', matchKey: '3c:ec:ef:47:00:03', matchIp: '192.168.178.74', matchLabel: 'hv-node-3' },
  { name: 'HV-Server 4', ip: '192.168.178.48', mac: '3c:ec:ef:48:00:04', note: '', created: stamp(30), done: stamp(3), status: 'ok', matchKey: '3c:ec:ef:48:00:04', matchIp: null, matchLabel: 'HV-Server 4' },
  { name: 'Backup-Node', ip: '192.168.178.52', mac: null, note: '', created: stamp(20), done: null, status: 'conflict', matchKey: null, matchIp: null, matchLabel: '' },
  { name: 'Storage 1', ip: '192.168.178.60', mac: null, note: 'arrives Friday', created: stamp(10), done: null, status: 'missing', matchKey: null, matchIp: null, matchLabel: '' },
]

let cancelScan = false
let cancelPorts = false

export const mockApi = {
  demo: true,
  async overview(): Promise<Overview> {
    return {
      current: { id: 'gw-3c-a6-2f-1a-08-11', dev: 'wlan0', ip: '192.168.178.31', net: '192.168.178.0/24', gateway: '192.168.178.1', known: true },
      currentError: null,
      networks: [
        { id: 'gw-3c-a6-2f-1a-08-11', label: 'Home', customLabel: 'Home', net: '192.168.178.0/24', gateway: '192.168.178.1', gatewayMac: '3c:a6:2f:1a:08:11', lastScan: NOW, devices: home.length, online: home.filter((d) => d.online).length, ignored: 1, skip: false, scans: 12, current: true },
        { id: 'gw-00-1b-21-00-00-10', label: 'Office', customLabel: 'Office', net: '10.20.0.0/22', gateway: '10.20.0.2', gatewayMac: '00:1b:21:00:00:10', lastScan: stamp(1000), devices: office.length, online: 11, ignored: 0, skip: true, scans: 7, current: false },
        { id: 'net-192.168.0.0-24', label: '192.168.0.0/24', customLabel: null, net: '192.168.0.0/24', gateway: '192.168.0.1', gatewayMac: null, lastScan: stamp(70000), devices: 6, online: 0, ignored: 0, skip: false, scans: 2, current: false },
      ],
    }
  },
  async devices(networkId: string): Promise<DeviceRow[]> {
    return structuredClone(data[networkId] ?? [])
  },
  async filterKeys(networkId: string, _filter: string): Promise<string[] | null> {
    void networkId
    return null // Demo: einfacher Textfilter in der Oberfläche
  },
  async savedFilters(): Promise<Record<string, string>> {
    return { pis: 'vendor:raspberry', printers: 'name:*print* -is:offline' }
  },
  async scan(req: ScanRequest, onEvent: (e: ScanEvent) => void): Promise<ScanSummary> {
    cancelScan = false
    onEvent({ kind: 'net', net: '192.168.178.0/24', dev: 'wlan0', ip: '192.168.178.31' })
    const list = home.filter((d) => d.online && !(req.skipKnown && !d.isNew))
    for (const d of list) {
      if (cancelScan) break
      await sleep(120)
      onEvent({ kind: 'host', ip: d.ip!, mac: d.mac!, vendor: d.vendor })
    }
    if (!req.skipNames && !cancelScan) {
      onEvent({ kind: 'names', count: list.length })
      await sleep(500)
    }
    return {
      networkId: 'gw-3c-a6-2f-1a-08-11', label: 'Home', found: list.length, new: 2, offline: 2, durationMs: 3400,
      partial: req.skipKnown || !!req.rangeFrom, complete: !cancelScan, firstScan: false, note: '', migrated: null,
      conflicts: [{ ip: '192.168.178.52', macs: ['00:25:90:aa:52:52', '3c:52:82:4f:a0:13'] }], expectedOk: [],
    }
  },
  async cancelScan() {
    cancelScan = true
  },
  async historyList(networkId: string): Promise<HistoryEntry[]> {
    const snaps = networkId === 'gw-3c-a6-2f-1a-08-11' ? homeSnapshots() : []
    return snaps.map((s, i) => {
      const older = snaps[i + 1]
      const d = older ? diff(older.devices, s.devices) : null
      return { index: i, time: s.time, devices: s.devices.length, note: s.note, skipped: 0, changes: d && { added: d.added.length, gone: d.gone.length, moved: d.moved.length } }
    })
  },
  async historySnapshot(_networkId: string, index: number): Promise<SnapshotInfo> {
    return homeSnapshots()[index]
  },
  async compare(_networkId: string, before: number, after: number): Promise<Comparison> {
    const s = homeSnapshots()
    return { before: s[before].time, after: s[after].time, ...diff(s[before].devices, s[after].devices) }
  },
  async setAlias(networkId: string, key: string, alias: string) {
    const d = data[networkId]?.find((x) => x.key === key)
    if (d) d.alias = alias.trim()
  },
  async setIgnored(networkId: string, keys: string[], ignored: boolean) {
    for (const d of data[networkId] ?? []) if (keys.includes(d.key)) d.ignored = ignored
  },
  async setSkip(_networkId: string, _skip: boolean) {},
  async renameNetwork(_networkId: string, _label: string) {},
  async wake(_mac: string): Promise<string[]> {
    return ['255.255.255.255', '192.168.178.255']
  },
  async portCategories(): Promise<Category[]> {
    return structuredClone(categories)
  },
  async savePortCategories(custom: { name: string; ports: string }[]): Promise<Category[]> {
    categories = [
      ...categories.filter((c) => !c.custom && !custom.some((x) => x.name === c.name)),
      ...custom.map((c) => ({ name: c.name, ports: parsePorts(c.ports), custom: true })),
    ]
    return structuredClone(categories)
  },
  async scanPorts(req: PortRequest, onEvent: (e: PortEvent) => void): Promise<PortResult> {
    cancelPorts = false
    const list = new Set<number>(req.ports ? parsePorts(req.ports) : [])
    for (const c of categories) if (req.categories.includes(c.name)) c.ports.forEach((p) => list.add(p))
    const ports = [...list].sort((a, b) => a - b)
    const d = Object.values(data).flat().find((x) => x.key === req.key)
    const open: number[] = []
    for (let i = 0; i < ports.length; i++) {
      if (cancelPorts) break
      await sleep(60)
      if ([22, 80, 443, 445, 631, 8009].includes(ports[i])) {
        open.push(ports[i])
        onEvent({ kind: 'open', port: ports[i], service: SERVICES[ports[i]] ?? '' })
      }
      onEvent({ kind: 'checked', done: i + 1, total: ports.length })
    }
    if (d && !cancelPorts) {
      d.openPorts = [...new Set([...d.openPorts.filter((p) => !ports.includes(p)), ...open])].sort((a, b) => a - b)
      d.portsChecked = NOW
    }
    return { ip: req.ip, checked: ports.length, open: open.map((port) => ({ port, service: SERVICES[port] ?? '' })), cancelled: cancelPorts }
  },
  async cancelPorts() {
    cancelPorts = true
  },
  async expected(_networkId: string): Promise<ExpectedRow[]> {
    return structuredClone(expectedList)
  },
  async expectAdd(_networkId: string, name: string, ip: string, mac: string, note: string): Promise<ExpectedRow[]> {
    if (expectedList.some((e) => e.name.toLowerCase() === name.trim().toLowerCase())) throw `'${name}' is already expected`
    if (!/^192\.168\.178\.(\d+)$/.test(ip)) throw `${ip} is not a device address in this network (192.168.178.0/24)`
    const at = home.find((d) => d.ip === ip && d.online)
    expectedList.push({ name: name.trim(), ip, mac: mac || null, note, created: NOW, done: null, status: at ? 'taken' : 'missing', matchKey: at?.key ?? null, matchIp: null, matchLabel: at ? at.alias || at.name : '' })
    return structuredClone(expectedList)
  },
  async expectRemove(_networkId: string, name: string): Promise<ExpectedRow[]> {
    expectedList = expectedList.filter((e) => e.name !== name)
    return structuredClone(expectedList)
  },
  async expectConfirm(networkId: string): Promise<ExpectedRow[]> {
    return this.expected(networkId)
  },
  async freeIps(_networkId: string, all: boolean): Promise<FreeIp[]> {
    const used = new Set(home.filter((d) => d.online || !all).map((d) => d.ip))
    const out: FreeIp[] = []
    for (let i = 1; i < 255; i++) {
      const ip = `192.168.178.${i}`
      if (used.has(ip)) continue
      const off = home.find((d) => d.ip === ip)
      out.push({ ip, last_seen: off ? off.lastSeen : null })
    }
    return out
  },
  async exportData(_history: boolean): Promise<number | null> {
    return home.length
  },
  async importData(dryRun: boolean, path?: string): Promise<{ path: string; report: ImportReport } | null> {
    return { path: path ?? 'netscan-export-demo.json', report: { networks_added: 0, devices_added: dryRun ? 3 : 0, devices_merged: 12, expected_added: 1, filters_added: 1, categories_added: 0, snapshots_added: 0, skipped: ["3c:52:82:4f:a0:13 is called 'printer' here and 'HP Lager' in the file – kept 'printer'"] } }
  },
  async notify(title: string, body: string) {
    console.info('notification:', title, body)
  },
  async windowAction(_action: 'minimize' | 'maximize' | 'close'): Promise<void> {},
  async info(): Promise<Info> {
    return { version: '0.1.0 (demo)', os: 'linux', probePath: '/usr/local/libexec/netscan/netscan-probe', probeFound: true, configPath: '~/.config/netscan/config.toml', portsPath: '~/.config/netscan/ports.toml', stateDir: '~/.local/state/netscan', historyKeep: 10 }
  },
}
