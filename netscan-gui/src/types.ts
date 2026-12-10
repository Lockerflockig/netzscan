// Spiegel der Rust-Strukturen aus src-tauri/src/dto.rs und commands.rs (Felder in camelCase).

export interface DeviceRow {
  key: string
  ip: string | null
  mac: string | null
  ip6: string[]
  vendor: string
  /** Kurzform wie in der Tabelle von netscan. */
  vendorShort: string
  name: string
  alias: string
  firstSeen: string
  lastSeen: string
  online: boolean
  ignored: boolean
  own: boolean
  gateway: boolean
  isNew: boolean
  randomMac: boolean
  rttMs: number | null
  openPorts: number[]
  portsChecked: string
}

export interface NetworkSummary {
  id: string
  label: string
  customLabel: string | null
  net: string
  gateway: string | null
  gatewayMac: string | null
  lastScan: string
  devices: number
  online: number
  ignored: number
  skip: boolean
  scans: number
  current: boolean
}

export interface CurrentNet {
  id: string
  dev: string
  ip: string
  net: string
  gateway: string | null
  known: boolean
}

export interface Overview {
  current: CurrentNet | null
  currentError: string | null
  networks: NetworkSummary[]
}

export interface Changes {
  added: number
  gone: number
  moved: number
}

export interface HistoryEntry {
  index: number
  time: string
  devices: number
  note: string
  skipped: number
  changes: Changes | null
}

export interface SnapshotInfo {
  index: number
  time: string
  label: string
  net: string
  dev: string
  ownIp: string | null
  gateway: string | null
  note: string
  devices: DeviceRow[]
}

export interface MovedRow {
  before: DeviceRow
  after: DeviceRow
}

export interface Comparison {
  before: string
  after: string
  added: DeviceRow[]
  gone: DeviceRow[]
  moved: MovedRow[]
  unchanged: DeviceRow[]
}

export interface ScanRequest {
  includeIgnored: boolean
  skipNames: boolean
  skipKnown: boolean
  rangeFrom: string
  rangeTo: string
  noHistory: boolean
}

export type ScanEvent =
  | { kind: 'net'; net: string; dev: string; ip: string }
  | { kind: 'host'; ip: string; mac: string; vendor: string }
  | { kind: 'names'; count: number }

export interface ScanSummary {
  networkId: string
  label: string
  found: number
  new: number
  offline: number
  durationMs: number
  partial: boolean
  complete: boolean
  firstScan: boolean
  note: string
  migrated: string | null
}

export interface Category {
  name: string
  ports: number[]
  custom: boolean
}

export interface PortRequest {
  networkId: string
  key: string
  ip: string
  categories: string[]
  ports: string
}

export type PortEvent =
  | { kind: 'open'; port: number; service: string }
  | { kind: 'checked'; done: number; total: number }

export interface OpenPort {
  port: number
  service: string
}

export interface PortResult {
  ip: string
  checked: number
  open: OpenPort[]
  cancelled: boolean
}

export interface Info {
  version: string
  probePath: string
  probeFound: boolean
  configPath: string | null
  portsPath: string | null
  stateDir: string | null
  historyKeep: number
}
