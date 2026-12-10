import { describe, expect, it, vi } from 'vitest'
import { ago, compressIps, DEFAULT_HIDE, expectStatusLabel, appearanceVars, glassHint, poller, formatPorts, groupByVendor, isHidden, parsePorts, shortIp, shortVendor, simpleMatch, sortDevices } from './logic'
import type { DeviceRow } from './types'

function dev(p: Partial<DeviceRow>): DeviceRow {
  return { key: p.mac ?? p.ip ?? 'k', ip: null, mac: null, ip6: [], vendor: '', vendorShort: '', name: '', alias: '', firstSeen: '', lastSeen: '', online: true, ignored: false, own: false, gateway: false, isNew: false, randomMac: false, rttMs: null, openPorts: [], portsChecked: '', conflict: false, ...p }
}

describe('ports', () => {
  it('parse and format like the Rust side', () => {
    expect(parsePorts('22, 80-82 443')).toEqual([22, 80, 81, 82, 443])
    expect(formatPorts([443, 80, 81, 82, 22])).toBe('22, 80-82, 443')
    expect(() => parsePorts('0')).toThrow()
    expect(() => parsePorts('90-80')).toThrow()
    expect(() => parsePorts(' ')).toThrow()
  })
})

describe('hiding', () => {
  it('hides ignored devices by default and vendors on request', () => {
    const a = dev({ ip: '10.0.0.2', vendor: 'Sonos, Inc.' })
    const b = dev({ ip: '10.0.0.3', ignored: true })
    expect(isHidden(a, DEFAULT_HIDE)).toBe(false)
    expect(isHidden(b, DEFAULT_HIDE)).toBe(true)
    expect(isHidden(a, { ...DEFAULT_HIDE, vendors: ['Sonos'] })).toBe(true)
    expect(isHidden(dev({ online: false }), { ...DEFAULT_HIDE, offline: true })).toBe(true)
  })
})

describe('devices', () => {
  const list = [dev({ ip: '10.0.0.20', name: 'b', vendor: 'Apple, Inc.' }), dev({ ip: '10.0.0.3', name: '', vendor: 'AVM GmbH' }), dev({ ip: '10.0.0.100', name: 'a', vendor: 'Apple, Inc.' })]
  it('sort by ip numerically and by name with blanks last', () => {
    expect(sortDevices(list, 'ip').map((d) => d.ip)).toEqual(['10.0.0.3', '10.0.0.20', '10.0.0.100'])
    expect(sortDevices(list, 'name').map((d) => d.name)).toEqual(['a', 'b', ''])
  })
  it('group by vendor, biggest first', () => {
    expect(groupByVendor(list).map((g) => [g.vendor, g.devices.length])).toEqual([['Apple', 2], ['AVM', 1]])
  })
  it('short vendor names', () => {
    expect(shortVendor('Raspberry Pi Trading Ltd')).toBe('Raspberry Pi Trading')
    expect(shortVendor('Samsung Electronics Co.,Ltd')).toBe('Samsung Electronics')
    expect(shortVendor('Intel Corporate')).toBe('Intel')
  })
  it('simple demo filter', () => {
    expect(simpleMatch(list[0], 'apple')).toBe(true)
    expect(simpleMatch(list[0], '-apple')).toBe(false)
  })
})

describe('time and addresses', () => {
  it('relative times', () => {
    const now = new Date(2026, 11, 10, 9, 12)
    expect(ago('2026-12-10 09:12', now)).toBe('just now')
    expect(ago('2026-12-10 09:08', now)).toBe('4 min ago')
    expect(ago('2026-12-08 09:12', now)).toBe('2 days ago')
    expect(ago('garbage', now)).toBe('')
  })
  it('short ips inside a /24', () => {
    expect(shortIp('192.168.178.23', '192.168.178.0/24')).toBe('.23')
    expect(shortIp('10.20.1.5', '10.20.0.0/22')).toBe('10.20.1.5')
  })
})

describe('expected', () => {
  it('labels every status with glyph and words', () => {
    expect(expectStatusLabel('ok')).toEqual({ glyph: '✓', text: 'as expected', tone: 'ok' })
    expect(expectStatusLabel('elsewhere').glyph).toBe('↔')
    expect(expectStatusLabel('taken').tone).toBe('bad')
    expect(expectStatusLabel('conflict').text).toContain('conflict')
    expect(expectStatusLabel('missing').tone).toBe('wait')
  })

  it('compresses free addresses into ranges', () => {
    expect(compressIps(['192.168.1.5', '192.168.1.6', '192.168.1.7', '192.168.1.9'])).toBe('192.168.1.5-7, 192.168.1.9')
    expect(compressIps([])).toBe('')
  })
})

describe('glassHint', () => {
  it('explains the blur per platform', () => {
    expect(glassHint('windows')).toContain('Windows')
    expect(glassHint('windows')).not.toContain('compositor')
    expect(glassHint('linux')).toContain('compositor')
    expect(glassHint('linux')).toContain('noblur')
    expect(glassHint('windows')).not.toContain('Acrylic')
  })
})

describe('poller', () => {
  it('does not start again when stopped during a running step', async () => {
    vi.useFakeTimers()
    let calls = 0
    let release: () => void = () => {}
    const p = poller(() => {
      calls++
      return new Promise<boolean>((r) => (release = () => r(false)))
    }, 1000)
    p.start()
    expect(calls).toBe(1)
    p.stop() // z. B. Ansicht verlassen, während gescannt wird
    release()
    await vi.runAllTimersAsync()
    expect(calls).toBe(1)
    vi.useRealTimers()
  })

  it('runs a single loop after stop and start during a running step', async () => {
    vi.useFakeTimers()
    let calls = 0
    const pending: (() => void)[] = []
    const p = poller(() => {
      calls++
      return new Promise<boolean>((r) => pending.push(() => r(false)))
    }, 1000)
    p.start()
    p.stop()
    p.start() // zweiter Schritt läuft
    pending.splice(0).forEach((f) => f())
    await vi.advanceTimersByTimeAsync(1000)
    expect(calls).toBe(3) // 2 Starts + genau 1 Wiederholung, nicht 2
    p.stop()
    vi.useRealTimers()
  })

  it('repeats until the step reports done, then calls onDone', async () => {
    vi.useFakeTimers()
    let calls = 0
    let done = false
    const p = poller(async () => ++calls === 3, 1000, () => (done = true))
    p.start()
    await vi.runAllTimersAsync()
    expect(calls).toBe(3)
    expect(done).toBe(true)
    expect(p.running).toBe(false)
    vi.useRealTimers()
  })
})

describe('appearanceVars', () => {
  const base = { backgroundOpacity: 20, panelOpacity: 70, textColor: '#e7e9ee', mutedColor: '#9ba3b0' }
  it('keeps everything solid when transparency is off', () => {
    const v = appearanceVars({ ...base, transparency: 'off' })
    expect(v['--bg-alpha']).toBe('1')
    expect(v['--panel-alpha']).toBe('1')
  })
  it('background only: window clear, panels solid', () => {
    const v = appearanceVars({ ...base, transparency: 'background' })
    expect(v['--bg-alpha']).toBe('0.2')
    expect(v['--panel-alpha']).toBe('1')
  })
  it('frosted glass: panels tinted with the chosen opacity', () => {
    expect(appearanceVars({ ...base, transparency: 'glass' })['--panel-alpha']).toBe('0.7')
  })
  it('see-through: panels have no background at all', () => {
    const v = appearanceVars({ ...base, transparency: 'clear' })
    expect(v['--panel-alpha']).toBe('0')
    expect(v['--bg-alpha']).toBe('0.2')
  })
  it('uses the chosen text colours and falls back on invalid ones', () => {
    expect(appearanceVars({ ...base, transparency: 'off', textColor: '#ffffff' })['--text']).toBe('#ffffff')
    expect(appearanceVars({ ...base, transparency: 'off', mutedColor: 'red; x' })['--muted']).toBe('#9ba3b0')
  })
})
