<script setup lang="ts">
// Alle Adressen eines Netzes als Raster: belegt (online/offline), Konflikt, frei. Klick kopiert die IP.
import { computed, ref } from 'vue'
import { compressIps, label } from '../logic'
import { copy } from '../state'
import type { DeviceRow } from '../types'

const props = defineProps<{ net: string; devices: DeviceRow[]; gateway: string | null }>()

type Cell = { ip: string; last: number; kind: 'free' | 'online' | 'offline' | 'conflict'; title: string; own: boolean; gw: boolean }

const MAX = 1024

const hosts = computed(() => {
  const [base, p] = props.net.split('/')
  const prefix = Number(p)
  if (!base || !(prefix >= 22 && prefix <= 30)) return []
  const n = base.split('.').reduce((a, b) => a * 256 + Number(b), 0) >>> 0
  const size = 2 ** (32 - prefix)
  const out: string[] = []
  for (let i = 1; i < size - 1 && out.length < MAX; i++) {
    const v = n + i
    out.push([v >>> 24, (v >>> 16) & 255, (v >>> 8) & 255, v & 255].join('.'))
  }
  return out
})

const cells = computed<Cell[]>(() =>
  hosts.value.map((ip) => {
    const ds = props.devices.filter((d) => d.ip === ip)
    const on = ds.filter((d) => d.online)
    const kind: Cell['kind'] = on.some((d) => d.conflict) ? 'conflict' : on.length ? 'online' : ds.length ? 'offline' : 'free'
    const names = ds.map((d) => `${label(d) || d.vendorShort || d.mac}${d.online ? '' : ' (offline)'}`)
    return { ip, last: Number(ip.split('.')[3]), kind, title: [ip, ...names].join('\n') || ip, own: ds.some((d) => d.own), gw: ip === props.gateway }
  }),
)

const counts = computed(() => ({
  online: cells.value.filter((c) => c.kind === 'online' || c.kind === 'conflict').length,
  offline: cells.value.filter((c) => c.kind === 'offline').length,
  free: cells.value.filter((c) => c.kind === 'free').length,
}))

const showFree = ref(false)
const freeList = computed(() => compressIps(cells.value.filter((c) => c.kind === 'free').map((c) => c.ip)))
</script>

<template>
  <section class="panel ipgrid" aria-label="Addresses">
    <header>
      <h2>Addresses</h2>
      <span class="legend">
        <span><i class="sw online" />online {{ counts.online }}</span>
        <span><i class="sw offline" />known, offline {{ counts.offline }}</span>
        <span><i class="sw free" />free {{ counts.free }}</span>
        <span><i class="sw conflict">!</i>conflict</span>
      </span>
      <button class="btn small" @click="showFree = !showFree">{{ showFree ? 'Hide' : 'List' }} free addresses</button>
    </header>
    <p v-if="!hosts.length" class="muted">The address grid is shown for networks from /22 to /30.</p>
    <div v-else class="cells" role="list">
      <button
        v-for="c in cells"
        :key="c.ip"
        role="listitem"
        class="cell"
        :class="[c.kind, { own: c.own, gw: c.gw }]"
        :title="c.title + '\n(click to copy)'"
        :aria-label="`${c.ip} ${c.kind}`"
        @click="copy(c.ip)"
      >
        {{ c.kind === 'conflict' ? '!' : c.last }}
      </button>
    </div>
    <p v-if="showFree" class="free mono">{{ freeList || 'none' }}</p>
  </section>
</template>

<style scoped>
.ipgrid {
  padding: 14px 16px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
header {
  display: flex;
  align-items: center;
  gap: 16px;
  flex-wrap: wrap;
}
h2 {
  font-size: 15px;
  margin: 0;
}
.legend {
  display: flex;
  gap: 14px;
  color: var(--text-2);
  font-size: 12px;
  margin-right: auto;
}
.legend span {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.sw {
  display: inline-grid;
  place-items: center;
  width: 12px;
  height: 12px;
  font-style: normal;
  font-size: 10px;
  font-weight: 700;
}
.cells {
  display: grid;
  grid-template-columns: repeat(32, minmax(0, 1fr));
  gap: 2px;
}
.cell {
  all: unset;
  box-sizing: border-box;
  height: 22px;
  display: grid;
  place-items: center;
  font: 10px var(--mono);
  color: var(--faint);
  cursor: pointer;
}
.cell:focus-visible {
  outline: 2px solid var(--accent);
}
.free,
.sw.free {
  background: var(--raised);
}
.cell.free:hover {
  color: var(--text);
}
.online,
.sw.online {
  background: color-mix(in srgb, var(--online) 55%, var(--raised));
  color: var(--text);
}
.offline,
.sw.offline {
  background: var(--raised);
  box-shadow: inset 0 0 0 1px var(--faint);
  color: var(--text-2);
}
.conflict,
.sw.conflict {
  background: var(--gone);
  color: #111;
  font-weight: 700;
}
.cell.own,
.cell.gw {
  box-shadow: inset 0 0 0 2px var(--text);
}
p.free {
  background: none;
  color: var(--text-2);
  margin: 0;
  word-break: break-word;
}
</style>
