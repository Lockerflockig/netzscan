// Einträge des Rechtsklick-Menüs für ein Gerät.

import { formatPorts, label, vendorLabel } from './logic'
import type { MenuItem } from './menu'
import { app, copy, scanPorts, setIgnored, settings, testDevice, wake } from './state'
import type { DeviceRow } from './types'

function short(ports: number[]): string {
  const s = formatPorts(ports)
  return s.length > 22 ? s.slice(0, 21) + '…' : s
}

export function deviceMenu(d: DeviceRow): MenuItem[] {
  const name = label(d) || d.ip || d.mac || 'Device'
  const vendor = vendorLabel(d)
  const all = [...new Set(app.categories.flatMap((c) => c.ports))]
  const copyItems: MenuItem[] = [
    { label: 'IP address', hint: d.ip ?? '', disabled: !d.ip, action: () => copy(d.ip!) },
    { label: 'MAC address', hint: d.mac ?? '', disabled: !d.mac, action: () => copy(d.mac!) },
    { label: 'Name', disabled: !label(d), action: () => copy(label(d)) },
  ]
  if (d.ip6.length) copyItems.push({ label: 'IPv6 address', action: () => copy(d.ip6[0]) })
  const portItems: MenuItem[] = [
    { label: 'All categories', hint: `${all.length} ports`, action: () => scanPorts(d, app.categories.map((c) => c.name)) },
    { separator: true },
    ...app.categories.map((c) => ({ label: c.name + (c.custom ? ' (own)' : ''), hint: short(c.ports), action: () => scanPorts(d, [c.name]) })),
    { separator: true },
    { label: 'Choose ports…', icon: 'pencil', action: () => (app.portDialog = d.key) },
  ]
  return [
    { head: name },
    { label: 'Details', icon: 'devices', action: () => (app.selectedKey = d.key) },
    { label: 'Test', hint: 'answers? ports?', icon: 'test', disabled: !d.ip, action: () => testDevice(d) },
    {
      label: 'Rename…',
      icon: 'pencil',
      action: () => {
        app.selectedKey = d.key
        app.focusAlias++
      },
    },
    { label: 'Copy', icon: 'copy', children: copyItems },
    { separator: true },
    { label: 'Scan ports', icon: 'ports', disabled: !d.ip, children: portItems },
    { label: 'Wake on LAN', icon: 'power', disabled: !d.mac, action: () => wake(d) },
    { separator: true },
    {
      label: `Hide vendor “${vendor}”`,
      icon: 'eyeOff',
      action: () => {
        if (!settings.hide.vendors.includes(vendor)) settings.hide.vendors.push(vendor)
      },
    },
    d.ignored
      ? { label: 'Stop ignoring', icon: 'eye', action: () => setIgnored([d.key], false) }
      : { label: 'Ignore', icon: 'eyeOff', disabled: d.own, action: () => setIgnored([d.key], true) },
  ]
}
