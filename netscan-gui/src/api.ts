// Zugriff auf die Rust-Seite. Im Tauri-Fenster über `invoke`, im normalen Browser
// (`npm run dev` ohne Tauri) mit Demo-Daten aus mock.ts.

import { Channel, invoke } from '@tauri-apps/api/core'
import { mockApi } from './mock'
import type {
  Category,
  Comparison,
  DeviceRow,
  ExpectedRow,
  FreeIp,
  ImportReport,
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
} from './types'

const tauriApi = {
  demo: false,
  overview: () => invoke<Overview>('overview'),
  devices: (networkId: string) => invoke<DeviceRow[]>('devices', { networkId }),
  /** Schlüssel der Treffer; `null` heißt: kein eigener Filter (nur im Demo-Modus). */
  filterKeys: (networkId: string, filter: string) => invoke<string[]>('filter_keys', { networkId, filter }) as Promise<string[] | null>,
  savedFilters: () => invoke<Record<string, string>>('saved_filters'),
  scan(request: ScanRequest, onEvent: (e: ScanEvent) => void): Promise<ScanSummary> {
    const ch = new Channel<ScanEvent>()
    ch.onmessage = onEvent
    return invoke<ScanSummary>('scan', { request, onEvent: ch })
  },
  cancelScan: () => invoke<void>('cancel_scan'),
  historyList: (networkId: string) => invoke<HistoryEntry[]>('history_list', { networkId }),
  historySnapshot: (networkId: string, index: number) => invoke<SnapshotInfo>('history_snapshot', { networkId, index }),
  compare: (networkId: string, before: number, after: number) => invoke<Comparison>('compare', { networkId, before, after }),
  setAlias: (networkId: string, key: string, alias: string) => invoke<void>('set_alias', { networkId, key, alias }),
  setIgnored: (networkId: string, keys: string[], ignored: boolean) => invoke<void>('set_ignored', { networkId, keys, ignored }),
  setSkip: (networkId: string, skip: boolean) => invoke<void>('set_skip', { networkId, skip }),
  renameNetwork: (networkId: string, label: string) => invoke<void>('rename_network', { networkId, label }),
  wake: (mac: string) => invoke<string[]>('wake', { mac }),
  portCategories: () => invoke<Category[]>('port_categories'),
  savePortCategories: (custom: { name: string; ports: string }[]) => invoke<Category[]>('save_port_categories', { custom }),
  scanPorts(request: PortRequest, onEvent: (e: PortEvent) => void): Promise<PortResult> {
    const ch = new Channel<PortEvent>()
    ch.onmessage = onEvent
    return invoke<PortResult>('scan_ports', { request, onEvent: ch })
  },
  cancelPorts: () => invoke<void>('cancel_ports'),
  info: () => invoke<Info>('info'),
  /** Eigene Titelleiste: Fenster minimieren, maximieren/wiederherstellen, schließen. */
  windowAction: async (action: 'minimize' | 'maximize' | 'close') => {
    const { getCurrentWindow } = await import('@tauri-apps/api/window')
    const w = getCurrentWindow()
    if (action === 'minimize') await w.minimize()
    else if (action === 'maximize') await w.toggleMaximize()
    else await w.close()
  },
  expected: (networkId: string) => invoke<ExpectedRow[]>('expected', { networkId }),
  expectAdd: (networkId: string, name: string, ip: string, mac: string, note: string) =>
    invoke<ExpectedRow[]>('expect_add', { networkId, name, ip, mac: mac || null, note }),
  expectRemove: (networkId: string, name: string) => invoke<ExpectedRow[]>('expect_remove', { networkId, name }),
  expectConfirm: (networkId: string) => invoke<ExpectedRow[]>('expect_confirm', { networkId }),
  freeIps: (networkId: string, all: boolean) => invoke<FreeIp[]>('free_ips', { networkId, all }),
  /** Fragt per Dateidialog nach dem Ziel; `null` = abgebrochen. Ergebnis: Anzahl Geräte. */
  async exportData(history: boolean): Promise<number | null> {
    const { save } = await import('@tauri-apps/plugin-dialog')
    const path = await save({ defaultPath: `netscan-export-${new Date().toISOString().slice(0, 10)}.json`, filters: [{ name: 'netscan export', extensions: ['json'] }] })
    if (!path) return null
    return invoke<number>('export_data', { path, history })
  },
  /** Datei wählen und (mit `dryRun` nur probeweise) übernehmen; `null` = abgebrochen. */
  async importData(dryRun: boolean, path?: string): Promise<{ path: string; report: ImportReport } | null> {
    if (!path) {
      const { open } = await import('@tauri-apps/plugin-dialog')
      const picked = await open({ multiple: false, filters: [{ name: 'netscan export', extensions: ['json'] }] })
      if (!picked || Array.isArray(picked)) return null
      path = picked
    }
    const report = await invoke<ImportReport>('import_data', { path, dryRun })
    return { path, report }
  },
  async notify(title: string, body: string) {
    const n = await import('@tauri-apps/plugin-notification')
    let ok = await n.isPermissionGranted()
    if (!ok) ok = (await n.requestPermission()) === 'granted'
    if (ok) n.sendNotification({ title, body })
  },
}

const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export const api: typeof tauriApi = inTauri ? tauriApi : mockApi

/** Fehler von invoke sind Texte; alles andere wird lesbar gemacht. */
export function message(e: unknown): string {
  if (typeof e === 'string') return e
  if (e instanceof Error) return e.message
  return String(e)
}
