// Gemeinsamer Zustand der Oberfläche und die Aktionen darauf.
// Einstellungen (Aussehen, Ansicht, Ausblende-Filter, Scan-Optionen) bleiben im localStorage.

import { reactive, watch } from 'vue'
import { api, message } from './api'
import { DEFAULT_HIDE, type HideOptions, type SortKey } from './logic'
import type { Category, DeviceRow, ExpectedRow, OpenPort, Overview, ScanRequest, ScanSummary } from './types'

export type View = 'devices' | 'expected' | 'networks' | 'history' | 'compare' | 'settings'
/** off = deckend; background = nur der Fensterhintergrund verschwindet; glass = Panels durchscheinend. */
export type Transparency = 'off' | 'background' | 'glass'
export type DeviceView = 'table' | 'tiles' | 'vendor'

export interface Settings {
  transparency: Transparency
  /** Deckkraft des Fensterhintergrunds in Prozent (bei background/glass). */
  backgroundOpacity: number
  /** Deckkraft der Panels in Prozent (nur glass). */
  panelOpacity: number
  sidebarAutoHide: boolean
  /** Automatisch scannen, solange das Fenster offen ist: Sekunden, 0 = aus. */
  autoScan: number
  /** Systembenachrichtigung bei neuen Geräten / bestätigten Erwartungen. */
  notify: boolean
  deviceView: DeviceView
  sort: SortKey
  sortDesc: boolean
  hide: HideOptions
  scan: ScanRequest
}

const DEFAULTS: Settings = {
  transparency: 'off',
  backgroundOpacity: 0,
  panelOpacity: 78,
  sidebarAutoHide: true,
  autoScan: 0,
  notify: true,
  deviceView: 'table',
  sort: 'ip',
  sortDesc: false,
  hide: DEFAULT_HIDE,
  scan: { includeIgnored: false, skipNames: false, skipKnown: false, rangeFrom: '', rangeTo: '', noHistory: false },
}

const KEY = 'netscan-gui.settings'

function loadSettings(): Settings {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? '{}') as Partial<Settings>
    return { ...DEFAULTS, ...raw, hide: { ...DEFAULTS.hide, ...raw.hide }, scan: { ...DEFAULTS.scan, ...raw.scan } }
  } catch {
    return structuredClone(DEFAULTS)
  }
}

export const settings = reactive<Settings>(loadSettings())
watch(settings, (s) => localStorage.setItem(KEY, JSON.stringify(s)), { deep: true })

/** Aussehen aufs Dokument übertragen (CSS liest data-transparency und die Variablen). */
export function applyAppearance() {
  const root = document.documentElement
  root.dataset.transparency = settings.transparency
  root.style.setProperty('--bg-alpha', String(settings.transparency === 'off' ? 1 : settings.backgroundOpacity / 100))
  root.style.setProperty('--panel-alpha', String(settings.transparency === 'glass' ? settings.panelOpacity / 100 : 1))
}
watch(() => [settings.transparency, settings.backgroundOpacity, settings.panelOpacity], applyAppearance)
// Unter Windows legt das System den Weichzeichner hinter das Fenster (unter Linux: der Compositor).
watch(
  () => settings.transparency,
  (t) => void api.setGlass(t === 'glass').catch(() => {}),
  { immediate: true },
)

export interface Toast {
  id: number
  text: string
  kind: 'info' | 'error'
}

export interface PortRun {
  key: string
  ip: string
  label: string
  running: boolean
  done: number
  total: number
  open: OpenPort[]
  cancelled: boolean
  error: string
}

export const app = reactive({
  demo: api.demo,
  view: 'devices' as View,
  overview: null as Overview | null,
  networkId: '',
  devices: [] as DeviceRow[],
  loading: false,
  selectedKey: '',
  scan: { running: false, phase: '', found: 0, seen: [] as string[], last: null as ScanSummary | null },
  categories: [] as Category[],
  ports: null as PortRun | null,
  toasts: [] as Toast[],
  /** Von „Verlauf“ an „Vergleich“ übergeben: Indizes der beiden Scans. */
  comparePick: null as { networkId: string; before: number; after: number } | null,
  /** Schlüssel des Geräts, für das der Port-Dialog offen ist. */
  portDialog: '',
  /** Hochzählen setzt den Fokus ins Namensfeld der Detailansicht. */
  focusAlias: 0,
  expected: [] as ExpectedRow[],
})

let toastId = 0
export function toast(text: string, kind: Toast['kind'] = 'info') {
  const id = ++toastId
  app.toasts.push({ id, text, kind })
  setTimeout(() => dismiss(id), kind === 'error' ? 8000 : 4000)
}
export function dismiss(id: number) {
  const i = app.toasts.findIndex((t) => t.id === id)
  if (i >= 0) app.toasts.splice(i, 1)
}

/** Führt eine Aktion aus und zeigt Fehler als Meldung. */
export async function attempt<T>(fn: () => Promise<T>): Promise<T | undefined> {
  try {
    return await fn()
  } catch (e) {
    toast(message(e), 'error')
    return undefined
  }
}

export function currentNetwork() {
  return app.overview?.networks.find((n) => n.id === app.networkId) ?? null
}

export async function loadOverview() {
  const ov = await attempt(() => api.overview())
  if (!ov) return
  app.overview = ov
  if (!app.networkId || !ov.networks.some((n) => n.id === app.networkId)) {
    app.networkId = ov.current?.id ?? ov.networks[0]?.id ?? ''
  }
}

export async function loadDevices() {
  if (!app.networkId) {
    app.devices = []
    return
  }
  app.loading = true
  const rows = await attempt(() => api.devices(app.networkId))
  app.loading = false
  if (rows) app.devices = rows
}

export async function selectNetwork(id: string) {
  app.networkId = id
  app.selectedKey = ''
  await loadDevices()
}

export async function loadCategories() {
  const c = await attempt(() => api.portCategories())
  if (c) app.categories = c
}

/** Scan des aktuellen Netzes mit den eingestellten Optionen. */
export async function runScan(overrides: Partial<ScanRequest> = {}): Promise<ScanSummary | undefined> {
  if (app.scan.running) return
  Object.assign(app.scan, { running: true, phase: 'Scanning', found: 0, seen: [] })
  const summary = await attempt(() =>
    api.scan({ ...settings.scan, ...overrides }, (e) => {
      if (e.kind === 'host') {
        app.scan.found++
        app.scan.seen.push(e.ip)
      } else if (e.kind === 'names') app.scan.phase = `Looking up ${e.count} names`
    }),
  )
  app.scan.running = false
  app.scan.phase = ''
  if (!summary) return
  app.scan.last = summary
  await loadOverview()
  app.networkId = summary.networkId
  await loadDevices()
  const parts = [`${summary.found} devices`]
  if (summary.new) parts.push(`${summary.new} new`)
  if (summary.offline) parts.push(`${summary.offline} offline`)
  toast(`${summary.complete ? 'Scan finished' : 'Scan stopped'}: ${parts.join(' · ')}${summary.partial ? ' (partial scan)' : ''}`)
  if (summary.migrated) toast(summary.migrated)
  if (summary.note) toast(summary.note)
  for (const c of summary.conflicts) toast(`IP conflict: ${c.ip} is used by ${c.macs.length} devices (${c.macs.join(', ')})`, 'error')
  for (const name of summary.expectedOk) toast(`✓ ${name} is there as expected`)
  await loadExpected()
  return summary
}

export async function loadExpected() {
  if (!app.networkId) return
  app.expected = (await attempt(() => api.expected(app.networkId))) ?? []
}

/** Kurztest: nur diese IP scannen (Erreichbarkeit, Antwortzeit), dann alle Port-Kategorien. */
export async function testDevice(d: DeviceRow) {
  if (!d.ip) return toast('This device has no IPv4 address.', 'error')
  const s = await runScan({ rangeFrom: d.ip, rangeTo: d.ip, skipKnown: false, noHistory: true })
  if (!s) return
  const now = app.devices.find((x) => x.key === d.key) ?? d
  toast(s.found > 0 && now.online ? `${d.ip} answers${now.rttMs != null ? ` (${now.rttMs.toFixed(1)} ms)` : ''}` : `${d.ip} does not answer`, s.found > 0 ? 'info' : 'error')
  await scanPorts(now, app.categories.map((c) => c.name))
}

/** Ein Durchlauf des automatischen Scans mit Benachrichtigung. */
export async function autoScanOnce() {
  if (app.scan.running) return
  const s = await runScan({ rangeFrom: '', rangeTo: '', skipKnown: false })
  if (!s || !settings.notify) return
  const lines: string[] = []
  if (s.new) lines.push(`${s.new} new device${s.new > 1 ? 's' : ''}`)
  lines.push(...s.expectedOk.map((n) => `${n} is there as expected`))
  if (s.conflicts.length) lines.push(`IP conflict on ${s.conflicts.map((c) => c.ip).join(', ')}`)
  if (lines.length) await attempt(() => api.notify(`netscan · ${s.label}`, lines.join('\n')))
}

/** Ports eines Geräts prüfen: Kategorien und/oder eigene Angabe („22, 8000-8100“). */
export async function scanPorts(d: DeviceRow, categories: string[], ports = '') {
  if (!d.ip) return toast('This device has no IPv4 address.', 'error')
  if (app.ports?.running) await api.cancelPorts()
  const run: PortRun = reactive({ key: d.key, ip: d.ip, label: d.alias || d.name || d.ip, running: true, done: 0, total: 0, open: [], cancelled: false, error: '' })
  app.ports = run
  app.selectedKey = d.key
  try {
    const res = await api.scanPorts({ networkId: app.networkId, key: d.key, ip: d.ip, categories, ports }, (e) => {
      if (e.kind === 'open') run.open.push({ port: e.port, service: e.service })
      else Object.assign(run, { done: e.done, total: e.total })
    })
    run.open = res.open
    run.cancelled = res.cancelled
    if (!res.cancelled) await loadDevices()
  } catch (e) {
    run.error = message(e)
  } finally {
    run.running = false
  }
}

export async function setIgnored(keys: string[], ignored: boolean) {
  await attempt(() => api.setIgnored(app.networkId, keys, ignored))
  await loadDevices()
}

export async function setAlias(key: string, alias: string) {
  const ok = await attempt(async () => {
    await api.setAlias(app.networkId, key, alias)
    return true
  })
  if (ok) await loadDevices()
  return ok === true
}

export async function wake(d: DeviceRow) {
  if (!d.mac) return
  const to = await attempt(() => api.wake(d.mac!))
  if (to) toast(`Wake-on-LAN sent to ${d.alias || d.name || d.mac} (${to.join(', ')})`)
}

export async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text)
  } catch {
    // Ältere WebKitGTK-Versionen: über ein unsichtbares Textfeld kopieren.
    const ta = document.createElement('textarea')
    ta.value = text
    ta.style.position = 'fixed'
    ta.style.opacity = '0'
    document.body.appendChild(ta)
    ta.select()
    const ok = document.execCommand('copy')
    ta.remove()
    if (!ok) return toast('Copying is not allowed here.', 'error')
  }
  toast(`Copied: ${text}`)
}
