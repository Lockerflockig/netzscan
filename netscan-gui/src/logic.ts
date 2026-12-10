// Reine Hilfsfunktionen ohne Vue und ohne Tauri – getestet in logic.test.ts.

import type { DeviceRow } from './types'

/** Was der Ausblende-Filter versteckt. */
export interface HideOptions {
  offline: boolean
  ignored: boolean
  randomMac: boolean
  own: boolean
  gateway: boolean
  /** Hersteller (wie angezeigt, siehe shortVendor), deren Geräte versteckt werden. */
  vendors: string[]
}

export const DEFAULT_HIDE: HideOptions = { offline: false, ignored: true, randomMac: false, own: false, gateway: false, vendors: [] }

/** Wie viele Kriterien des Ausblende-Filters aktiv sind (für die Zahl am Knopf). */
export function hiddenCriteria(h: HideOptions): number {
  return [h.offline, h.ignored, h.randomMac, h.own, h.gateway].filter(Boolean).length + h.vendors.length
}

export function isHidden(d: DeviceRow, h: HideOptions): boolean {
  return (
    (h.offline && !d.online) ||
    (h.ignored && d.ignored) ||
    (h.randomMac && d.randomMac) ||
    (h.own && d.own) ||
    (h.gateway && d.gateway) ||
    h.vendors.includes(vendorLabel(d))
  )
}

const SUFFIXES = new Set(['inc', 'inc.', 'incorporated', 'ltd', 'ltd.', 'limited', 'llc', 'gmbh', 'co', 'co.', 'corp', 'corp.', 'corporation', 'corporate', 'ag', 's.a.', 'b.v.', 'kg', 'plc', '&', 'and', 'und'])

/** Herstellernamen kürzen (nur Ersatz im Demo-Modus; die App bekommt `vendorShort` von Rust). */
export function shortVendor(v: string): string {
  const words = v.replace(/\([^)]*\)/g, '').split(/[\s,]+/).filter(Boolean)
  while (words.length > 1 && SUFFIXES.has(words[words.length - 1].toLowerCase())) words.pop()
  const cut = words.join(' ') || v
  return cut.length > 28 ? cut.slice(0, 27) + '…' : cut
}

/** Anzeige des Herstellers, auch für zufällige MACs und Unbekannte. */
export function vendorLabel(d: DeviceRow): string {
  if (d.vendorShort) return d.vendorShort
  if (d.vendor) return shortVendor(d.vendor)
  if (d.randomMac) return 'random MAC'
  return 'unknown'
}

/** Anzeigename: eigener Name, sonst aufgelöster Name, sonst leer. */
export function label(d: DeviceRow): string {
  return d.alias || d.name
}

export type SortKey = 'ip' | 'name' | 'mac' | 'vendor' | 'seen'

function ipNum(ip: string | null): number {
  if (!ip) return Number.MAX_SAFE_INTEGER
  return ip.split('.').reduce((n, o) => n * 256 + Number(o), 0)
}

/** Sortiert eine Kopie; bei Gleichstand nach IP. Leere Werte ans Ende. */
export function sortDevices(list: DeviceRow[], key: SortKey, desc = false): DeviceRow[] {
  const text = (a: string, b: string) => (a === '' ? 1 : 0) - (b === '' ? 1 : 0) || a.localeCompare(b, undefined, { sensitivity: 'base' })
  const cmp = (a: DeviceRow, b: DeviceRow): number => {
    switch (key) {
      case 'name':
        return text(label(a), label(b))
      case 'mac':
        return text(a.mac ?? '', b.mac ?? '')
      case 'vendor':
        return text(a.vendor, b.vendor)
      case 'seen':
        return b.lastSeen.localeCompare(a.lastSeen)
      default:
        return 0
    }
  }
  const sorted = [...list].sort((a, b) => cmp(a, b) || ipNum(a.ip) - ipNum(b.ip))
  return desc ? sorted.reverse() : sorted
}

/** Gruppiert nach Hersteller, größte Gruppe zuerst. */
export function groupByVendor(list: DeviceRow[]): { vendor: string; devices: DeviceRow[] }[] {
  const map = new Map<string, DeviceRow[]>()
  for (const d of list) {
    const v = vendorLabel(d)
    map.set(v, [...(map.get(v) ?? []), d])
  }
  return [...map.entries()]
    .map(([vendor, devices]) => ({ vendor, devices }))
    .sort((a, b) => b.devices.length - a.devices.length || a.vendor.localeCompare(b.vendor))
}

/** Einfacher Textfilter für den Demo-Modus (die App nutzt den Filter von netscan). */
export function simpleMatch(d: DeviceRow, query: string): boolean {
  const hay = [d.ip, d.mac, d.name, d.alias, d.vendor].join(' ').toLowerCase()
  return query
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean)
    .every((w) => (w.startsWith('-') || w.startsWith('!') ? !hay.includes(w.slice(1)) : hay.includes(w.replace(/^\w+:/, ''))))
}

/** „2026-12-10 09:12“ relativ zu `now`: „just now“, „4 min ago“, „5 h ago“, „2 days ago“. */
export function ago(stamp: string, now: Date = new Date()): string {
  const t = parseStamp(stamp)
  if (!t) return ''
  const min = Math.round((now.getTime() - t.getTime()) / 60000)
  if (min < 1) return 'just now'
  if (min < 60) return `${min} min ago`
  const h = Math.round(min / 60)
  if (h < 48) return `${h} h ago`
  return `${Math.round(h / 24)} days ago`
}

/** Ortszeit-Stempel von netscan („2026-12-10 09:12“ oder mit Sekunden). */
export function parseStamp(stamp: string): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2})(?::(\d{2}))?/.exec(stamp)
  if (!m) return null
  return new Date(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], +(m[6] ?? 0))
}

/** „Dec 10, 09:12“ */
export function shortTime(stamp: string): string {
  const t = parseStamp(stamp)
  if (!t) return stamp
  const month = t.toLocaleString('en', { month: 'short' })
  return `${month} ${t.getDate()}, ${String(t.getHours()).padStart(2, '0')}:${String(t.getMinutes()).padStart(2, '0')}`
}

/** Letztes Oktett hervorheben: in derselben /24 reicht „.23“. */
export function shortIp(ip: string | null, net: string): string {
  if (!ip) return '–'
  const prefix = net.split('/')[0]?.split('.').slice(0, 3).join('.')
  return net.endsWith('/24') && ip.startsWith(prefix + '.') ? '.' + ip.split('.')[3] : ip
}

/** „22, 80-82“ → Liste; wirft bei Fehlern (gleiche Regeln wie ports::parse_ports in Rust). */
export function parsePorts(spec: string): number[] {
  const out = new Set<number>()
  for (const part of spec.split(/[\s,]+/).filter(Boolean)) {
    const [a, b] = part.split('-')
    const num = (s: string | undefined) => {
      const n = Number(s)
      if (!s || !Number.isInteger(n) || n < 1 || n > 65535) throw new Error(`invalid port '${s ?? ''}' (allowed: 1–65535)`)
      return n
    }
    if (b === undefined) out.add(num(a))
    else {
      const [x, y] = [num(a), num(b)]
      if (x > y) throw new Error(`invalid range '${part}'`)
      for (let p = x; p <= y; p++) out.add(p)
    }
  }
  if (out.size === 0) throw new Error('no ports given (example: 22, 80-90)')
  return [...out].sort((x, y) => x - y)
}

export function formatPorts(ports: number[]): string {
  const s = [...new Set(ports)].sort((a, b) => a - b)
  const parts: string[] = []
  for (let i = 0; i < s.length; i++) {
    const start = s[i]
    while (i + 1 < s.length && s[i + 1] === s[i] + 1) i++
    parts.push(s[i] === start ? `${start}` : `${start}-${s[i]}`)
  }
  return parts.join(', ')
}

/** Ist das eine gültige IPv4-Adresse? */
export function isIpv4(s: string): boolean {
  const parts = s.trim().split('.')
  return parts.length === 4 && parts.every((p) => /^\d{1,3}$/.test(p) && Number(p) <= 255)
}

const SERVICES: Record<number, string> = {
  21: 'ftp', 22: 'ssh', 23: 'telnet', 25: 'smtp', 53: 'dns', 80: 'http', 110: 'pop3', 139: 'netbios', 143: 'imap',
  443: 'https', 445: 'smb', 465: 'smtp submission', 515: 'lpd', 548: 'afp', 554: 'rtsp', 587: 'smtp submission',
  631: 'ipp', 873: 'rsync', 993: 'imaps', 995: 'pop3s', 1400: 'sonos', 1883: 'mqtt', 1935: 'rtmp', 2049: 'nfs',
  3306: 'mysql', 3389: 'rdp', 5432: 'postgresql', 5900: 'vnc', 6379: 'redis', 6668: 'tuya', 7000: 'airplay',
  8000: 'http-alt', 8008: 'cast', 8009: 'cast', 8080: 'http-alt', 8096: 'jellyfin', 8123: 'home assistant',
  8443: 'https-alt', 8883: 'mqtt tls', 8888: 'http-alt', 9100: 'jetdirect', 9200: 'elasticsearch', 27017: 'mongodb',
  32400: 'plex',
}

/** Bekannter Dienst hinter einem Port (wie ports::service in Rust). */
export function serviceName(port: number): string {
  return SERVICES[port] ?? ''
}

export type ExpectStatus = 'ok' | 'elsewhere' | 'taken' | 'conflict' | 'missing'

/** Zeichen, Text und Tonart für den Status eines erwarteten Geräts (immer Zeichen + Wort). */
export function expectStatusLabel(s: ExpectStatus): { glyph: string; text: string; tone: 'ok' | 'warn' | 'bad' | 'wait' } {
  switch (s) {
    case 'ok':
      return { glyph: '✓', text: 'as expected', tone: 'ok' }
    case 'elsewhere':
      return { glyph: '↔', text: 'found at another IP', tone: 'warn' }
    case 'taken':
      return { glyph: '✗', text: 'IP already used', tone: 'bad' }
    case 'conflict':
      return { glyph: '!', text: 'IP conflict', tone: 'bad' }
    case 'missing':
      return { glyph: '–', text: 'not found yet', tone: 'wait' }
  }
}

/** `['…5', '…6', '…7', '…9']` → `'192.168.1.5-7, 192.168.1.9'` (wie `netscan free`). */
export function compressIps(ips: string[]): string {
  const num = (ip: string) => ip.split('.').reduce((a, b) => a * 256 + Number(b), 0)
  const parts: string[] = []
  for (let i = 0; i < ips.length; i++) {
    const start = ips[i]
    let end = start
    while (i + 1 < ips.length && num(ips[i + 1]) === num(end) + 1) end = ips[++i]
    parts.push(start === end ? start : `${start}-${end.split('.')[3]}`)
  }
  return parts.join(', ')
}

/** Hinweis zur Transparenz, je nach Betriebssystem (`info().os`). Das System kann nur das ganze
 *  Fenster weichzeichnen, deshalb arbeitet netscan ohne Blur des Desktops. */
export function glassHint(os: string): string {
  const common = 'Glass panels are frosted and tinted; what is behind the window is not blurred. Panels stop at 45 % so text stays readable.'
  if (os === 'windows') return `Windows shows the desktop through the window. ${common}`
  return `Needs a compositor (KWin, Hyprland, Sway, picom …). ${common} If your compositor blurs the whole window, switch that off for netscan to keep it clear, e.g. on Hyprland a windowrule with noblur for its class (see hyprctl clients).`
}

/** Ruft `step` alle `ms` Millisekunden auf, bis es `true` liefert oder `stop()` kommt.
 *  Ein `stop()` während eines laufenden Schritts verhindert jeden weiteren. */
export function poller(step: () => Promise<boolean>, ms: number, onDone?: () => void) {
  let timer: ReturnType<typeof setTimeout> | undefined
  let on = false
  let run = 0 // jeder start() beginnt einen neuen Lauf; alte Schritte enden still
  async function tick(mine: number) {
    if (!on || mine !== run) return
    const done = await step().catch(() => false)
    if (!on || mine !== run) return
    if (done) {
      on = false
      onDone?.()
      return
    }
    timer = setTimeout(() => void tick(mine), ms)
  }
  return {
    get running() {
      return on
    },
    start() {
      if (on) return
      on = true
      void tick(++run)
    },
    stop() {
      on = false
      clearTimeout(timer)
    },
  }
}

export type Transparency = 'off' | 'background' | 'glass' | 'clear'
export const TEXT_COLOR = '#e7e9ee'
export const MUTED_COLOR = '#9ba3b0'

/** CSS-Variablen für das Aussehen (werden auf <html> gesetzt). */
export function appearanceVars(s: {
  transparency: Transparency
  backgroundOpacity: number
  panelOpacity: number
  textColor: string
  mutedColor: string
}): Record<string, string> {
  const hex = (c: string, fallback: string) => (/^#[0-9a-f]{6}$/i.test(c) ? c : fallback)
  const t = s.transparency
  const bg = t === 'off' ? 1 : s.backgroundOpacity / 100
  const panel = t === 'glass' ? s.panelOpacity / 100 : t === 'clear' ? 0 : 1
  return {
    '--bg-alpha': String(bg),
    '--panel-alpha': String(panel),
    '--text': hex(s.textColor, TEXT_COLOR),
    '--muted': hex(s.mutedColor, MUTED_COLOR),
  }
}
