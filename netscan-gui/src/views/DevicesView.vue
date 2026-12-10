<script setup lang="ts">
// Geräte des gewählten Netzes: Tabelle, Kacheln oder nach Hersteller; Filter, Ausblende-Filter,
// Rechtsklick-Menü und Detailansicht.
import { computed, ref, watch } from 'vue'
import Icon from '../components/Icon.vue'
import HideFilter from '../components/HideFilter.vue'
import ScanButton from '../components/ScanButton.vue'
import DeviceDetail from '../components/DeviceDetail.vue'
import { api, message } from '../api'
import { ago, groupByVendor, isHidden, label, shortIp, simpleMatch, sortDevices, vendorLabel, type SortKey } from '../logic'
import { deviceMenu } from '../deviceMenu'
import { openMenu, openMenuAt } from '../menu'
import { app, currentNetwork, settings } from '../state'
import type { DeviceRow } from '../types'

const query = ref('')
const matchKeys = ref<Set<string> | null>(null)
const filterError = ref('')
const saved = ref<Record<string, string>>({})
api.savedFilters().then((s) => (saved.value = s), () => {})

// Filter von netscan (Syntax wie `netscan find`), kurz verzögert beim Tippen.
let timer: number | undefined
watch([query, () => app.devices, () => app.networkId], () => {
  clearTimeout(timer)
  timer = window.setTimeout(async () => {
    const q = query.value.trim()
    if (!q) {
      matchKeys.value = null
      filterError.value = ''
      return
    }
    try {
      const keys = await api.filterKeys(app.networkId, q)
      matchKeys.value = keys ? new Set(keys) : new Set(app.devices.filter((d) => simpleMatch(d, q)).map((d) => d.key))
      filterError.value = ''
    } catch (e) {
      filterError.value = message(e)
    }
  }, 180)
})

const matching = computed(() => app.devices.filter((d) => !matchKeys.value || matchKeys.value.has(d.key)))
const visible = computed(() => sortDevices(matching.value.filter((d) => !isHidden(d, settings.hide)), settings.sort, settings.sortDesc))
const hiddenCount = computed(() => matching.value.length - visible.value.length)
const groups = computed(() => groupByVendor(visible.value))
const selected = computed(() => app.devices.find((d) => d.key === app.selectedKey) ?? null)
const net = computed(() => currentNetwork())
const counts = computed(() => ({
  online: app.devices.filter((d) => d.online).length,
  offline: app.devices.filter((d) => !d.online).length,
  fresh: app.devices.filter((d) => d.isNew).length,
}))
const live = computed(() => new Set(app.scan.seen))

const columns: { key: SortKey; label: string; width: string }[] = [
  { key: 'name', label: 'Name', width: '30%' },
  { key: 'ip', label: 'IP', width: '15%' },
  { key: 'mac', label: 'MAC', width: '21%' },
  { key: 'vendor', label: 'Vendor', width: '18%' },
  { key: 'seen', label: 'Last seen', width: '16%' },
]
function sortBy(k: SortKey) {
  if (settings.sort === k) settings.sortDesc = !settings.sortDesc
  else Object.assign(settings, { sort: k, sortDesc: false })
}
function ariaSort(k: SortKey) {
  return settings.sort === k ? (settings.sortDesc ? 'descending' : 'ascending') : undefined
}

function seen(d: DeviceRow) {
  if (d.online) return d.rttMs != null ? `now · ${d.rttMs.toFixed(1)} ms` : 'now'
  return d.lastSeen ? ago(d.lastSeen) : 'offline'
}

function select(d: DeviceRow) {
  app.selectedKey = app.selectedKey === d.key ? '' : d.key
}
function onKey(e: KeyboardEvent, d: DeviceRow, i: number) {
  const list = visible.value
  if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
    e.preventDefault()
    openMenuAt(e.currentTarget as HTMLElement, deviceMenu(d))
  } else if (e.key === 'Enter' || e.key === ' ') {
    e.preventDefault()
    select(d)
  } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault()
    const next = list[i + (e.key === 'ArrowDown' ? 1 : -1)]
    if (next) {
      app.selectedKey = next.key
      const row = (e.currentTarget as HTMLElement).parentElement?.children[i + (e.key === 'ArrowDown' ? 1 : -1)] as HTMLElement | undefined
      row?.focus()
    }
  }
}
function useSaved(name: string) {
  query.value = `@${name}`
}
</script>

<template>
  <div class="view">
    <header class="top panel">
      <div class="title">
        <h1>Devices</h1>
        <span v-if="net" class="muted">
          <template v-if="net.label !== net.net">{{ net.label }} · </template><span class="mono">{{ net.net }}</span>
          <template v-if="net.gateway"> · gateway <span class="mono">{{ net.gateway }}</span></template>
        </span>
        <span v-else class="muted">{{ app.overview?.currentError ?? 'No network yet – start a scan.' }}</span>
      </div>
      <div class="tools">
        <span v-if="app.scan.running" class="scanning" role="status"><span class="pulse" />{{ app.scan.phase }} … {{ app.scan.found }} found</span>
        <div class="segmented" role="group" aria-label="View">
          <button :aria-pressed="settings.deviceView === 'table'" @click="settings.deviceView = 'table'">Table</button>
          <button :aria-pressed="settings.deviceView === 'tiles'" @click="settings.deviceView = 'tiles'">Tiles</button>
          <button :aria-pressed="settings.deviceView === 'vendor'" @click="settings.deviceView = 'vendor'">By vendor</button>
        </div>
        <ScanButton />
      </div>
    </header>

    <div class="bar panel">
      <label class="search" :class="{ invalid: filterError }">
        <Icon name="search" style="color: var(--muted)" />
        <span class="sr-only">Filter</span>
        <input v-model="query" class="mono" placeholder="Filter: vendor:apple is:new -is:offline @saved" spellcheck="false" />
        <button v-if="query" class="btn ghost small" aria-label="Clear filter" @click="query = ''"><Icon name="close" :size="14" /></button>
      </label>
      <button v-for="(_, name) in saved" :key="name" class="btn small ghost mono" :title="saved[name]" @click="useSaved(String(name))">@{{ name }}</button>
      <span class="stats">
        <span><b>{{ counts.online }}</b> online</span>
        <span v-if="counts.fresh"><span class="glyph added" aria-hidden="true">+</span><b>{{ counts.fresh }}</b> new</span>
        <span><b>{{ counts.offline }}</b> offline</span>
      </span>
      <HideFilter :devices="app.devices" />
    </div>
    <div v-if="filterError" class="filter-error" role="alert">{{ filterError }}</div>

    <div class="body">
      <div class="main panel" :class="{ empty: !visible.length }">
        <div v-if="!visible.length" class="placeholder">
          <template v-if="app.loading">Loading …</template>
          <template v-else-if="!app.devices.length">No devices known on this network yet. Start a scan.</template>
          <template v-else>No device matches.</template>
          <button v-if="hiddenCount" class="btn small" @click="Object.assign(settings.hide, { offline: false, ignored: false, randomMac: false, own: false, gateway: false, vendors: [] })">
            Show {{ hiddenCount }} hidden
          </button>
        </div>

        <div v-else-if="settings.deviceView === 'table'" class="table-box">
          <table class="t" style="min-width: 640px">
            <thead>
              <tr>
                <th v-for="c in columns" :key="c.key" scope="col" :style="{ width: c.width }" :aria-sort="ariaSort(c.key)">
                  <button @click="sortBy(c.key)">{{ c.label }}<span v-if="settings.sort === c.key" aria-hidden="true"> {{ settings.sortDesc ? '↓' : '↑' }}</span></button>
                </th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="(d, i) in visible"
                :key="d.key"
                tabindex="0"
                :class="{ selected: d.key === app.selectedKey, dim: !d.online || d.ignored, live: d.ip && live.has(d.ip) }"
                :aria-selected="d.key === app.selectedKey"
                @click="select(d)"
                @contextmenu="openMenu($event, deviceMenu(d))"
                @keydown="onKey($event, d, i)"
              >
                <td>
                  <div class="name">
                    <span class="dot" :class="{ off: !d.online }" :title="d.online ? 'online' : 'offline'" />
                    <span class="label">{{ label(d) || '–' }}</span>
                    <span v-if="d.isNew" class="chip new"><span class="glyph added" aria-hidden="true">+</span>New</span>
                    <span v-if="d.conflict" class="chip conflict" title="Another device answers on the same IP"><span class="glyph" aria-hidden="true">!</span>IP conflict</span>
                    <span v-if="d.gateway" class="chip">Gateway</span>
                    <span v-if="d.own" class="chip">This device</span>
                    <span v-if="d.ignored" class="chip">Ignored</span>
                    <span v-if="d.openPorts.length" class="chip" :title="'Open ports: ' + d.openPorts.join(', ')">{{ d.openPorts.length }} ports</span>
                  </div>
                </td>
                <td class="mono" :title="d.ip ?? ''">{{ net ? shortIp(d.ip, net.net) : d.ip }}</td>
                <td class="mono">{{ d.mac ?? '–' }}</td>
                <td :class="{ muted: !d.vendor }">{{ vendorLabel(d) }}</td>
                <td class="muted">{{ seen(d) }}</td>
              </tr>
            </tbody>
          </table>
        </div>

        <div v-else-if="settings.deviceView === 'tiles'" class="tiles">
          <button
            v-for="d in visible"
            :key="d.key"
            class="tile"
            :class="{ selected: d.key === app.selectedKey, off: !d.online, fresh: d.isNew }"
            @click="select(d)"
            @contextmenu="openMenu($event, deviceMenu(d))"
            @keydown.shift.f10.prevent="openMenuAt($event.currentTarget as HTMLElement, deviceMenu(d))"
          >
            <span class="tile-head">
              <span class="dot" :class="{ off: !d.online }" />
              <b>{{ label(d) || '–' }}</b>
              <span v-if="d.conflict" class="chip conflict" style="margin-left: auto"><span class="glyph">!</span>IP conflict</span>
              <span v-else-if="d.isNew" class="chip new" style="margin-left: auto"><span class="glyph added">+</span>New</span>
              <span v-else-if="d.gateway" class="chip" style="margin-left: auto">Gateway</span>
              <span v-else-if="d.own" class="chip" style="margin-left: auto">You</span>
            </span>
            <span class="mono ip">{{ d.ip ?? d.ip6[0] ?? '–' }}</span>
            <span class="muted">{{ vendorLabel(d) }}</span>
            <span class="mono faint">{{ d.mac }}</span>
          </button>
        </div>

        <div v-else class="groups">
          <section v-for="g in groups" :key="g.vendor">
            <h3>{{ g.vendor }} <span class="faint">{{ g.devices.length }}</span></h3>
            <table class="t">
              <tbody>
                <tr
                  v-for="d in g.devices"
                  :key="d.key"
                  tabindex="0"
                  :class="{ selected: d.key === app.selectedKey, dim: !d.online }"
                  @click="select(d)"
                  @contextmenu="openMenu($event, deviceMenu(d))"
                  @keydown.enter="select(d)"
                >
                  <td style="width: 40%">
                    <div class="name"><span class="dot" :class="{ off: !d.online }" />{{ label(d) || '–' }}</div>
                  </td>
                  <td class="mono" style="width: 25%">{{ d.ip ?? '–' }}</td>
                  <td class="mono" style="width: 35%">{{ d.mac }}</td>
                </tr>
              </tbody>
            </table>
          </section>
        </div>
      </div>
      <DeviceDetail v-if="selected" :device="selected" class="side" />
    </div>
  </div>
</template>

<style scoped>
.view {
  display: flex;
  flex-direction: column;
  gap: var(--gap);
  height: 100%;
  min-width: 0;
}
.top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 14px 18px;
}
.title {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
h1 {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
}
.tools {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
}
.scanning {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  color: var(--text-2);
}
.pulse {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--added);
  animation: pulse 1s ease-in-out infinite alternate;
}
@keyframes pulse {
  to {
    opacity: 0.3;
  }
}
.bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  padding: 8px;
}
.search {
  flex: 1 1 300px;
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 36px;
  padding: 0 4px 0 10px;
  border: 1px solid var(--line);
  background: rgba(var(--bg-rgb), 0.85);
}
.search:focus-within {
  border-color: var(--accent-text);
}
.search.invalid {
  border-color: var(--gone);
}
.search input {
  flex: 1;
  min-width: 0;
  border: 0;
  outline: none;
  background: transparent;
}
.stats {
  display: flex;
  gap: 14px;
  padding: 0 8px;
  color: var(--muted);
}
.stats b {
  color: var(--text);
  font-weight: 500;
  margin-right: 3px;
}
.filter-error {
  padding: 6px 12px;
  color: #f0a27a;
  background: rgba(231, 102, 36, 0.12);
  border: 1px solid rgba(231, 102, 36, 0.4);
}
.body {
  flex: 1;
  min-height: 0;
  display: flex;
  gap: var(--gap);
}
.main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
.side {
  width: 320px;
  flex: none;
}
@media (max-width: 860px) {
  .body {
    flex-direction: column;
  }
  .side {
    width: auto;
  }
}
.table-box {
  flex: 1;
}
.name {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.name .label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.placeholder {
  margin: auto;
  padding: 40px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  color: var(--muted);
}
.tiles {
  flex: 1;
  overflow: auto;
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
  gap: var(--gap);
  padding: var(--gap);
  align-content: start;
}
.tile {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 12px;
  border: 1px solid var(--line-soft);
  background: var(--raised);
  text-align: left;
  cursor: pointer;
  min-width: 0;
}
.tile:hover {
  border-color: #3a404c;
}
.tile.selected {
  border-color: var(--accent-text);
  background: var(--select);
}
.tile.fresh {
  border-color: #2b4f7c;
}
.tile.off {
  background: transparent;
  border-style: dashed;
  color: var(--faint);
}
.tile-head {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.tile-head b {
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.tile .ip {
  font-size: 15px;
}
.groups {
  flex: 1;
  overflow: auto;
  padding: 4px 0 12px;
}
.groups h3 {
  margin: 14px 12px 4px;
  font-size: 13px;
  font-weight: 600;
}
</style>
