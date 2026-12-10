// Zugriff auf die Rust-Seite. Im Tauri-Fenster über `invoke`, im normalen Browser
// (`npm run dev` ohne Tauri) mit Demo-Daten aus mock.ts.

import { Channel, invoke } from '@tauri-apps/api/core'
import { mockApi } from './mock'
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
}

const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export const api: typeof tauriApi = inTauri ? tauriApi : mockApi

/** Fehler von invoke sind Texte; alles andere wird lesbar gemacht. */
export function message(e: unknown): string {
  if (typeof e === 'string') return e
  if (e instanceof Error) return e.message
  return String(e)
}
