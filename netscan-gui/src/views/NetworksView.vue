<script setup lang="ts">
// Alle bekannten Netze: umbenennen, Skip-Modus, zu Geräten oder Verlauf springen.
import { computed, ref } from 'vue'
import Icon from '../components/Icon.vue'
import IpGrid from '../components/IpGrid.vue'
import { api } from '../api'
import { ago, shortTime } from '../logic'
import { app, attempt, loadOverview, selectNetwork, toast } from '../state'
import type { NetworkSummary } from '../types'

const chosen = computed(() => app.overview?.networks.find((n) => n.id === app.networkId) ?? null)
const editing = ref('')
const draft = ref('')

function edit(n: NetworkSummary) {
  editing.value = n.id
  draft.value = n.customLabel ?? ''
}
async function save(n: NetworkSummary) {
  editing.value = ''
  if ((n.customLabel ?? '') === draft.value.trim()) return
  const ok = await attempt(async () => {
    await api.renameNetwork(n.id, draft.value)
    return true
  })
  if (ok) await loadOverview()
}
async function skip(n: NetworkSummary, on: boolean) {
  await attempt(() => api.setSkip(n.id, on))
  await loadOverview()
  toast(on ? `Ignored devices of ${n.label} are no longer scanned.` : `Ignored devices of ${n.label} are scanned again (and hidden).`)
}
async function open(n: NetworkSummary, view: 'devices' | 'history') {
  await selectNetwork(n.id)
  app.view = view
}
</script>

<template>
  <div class="view">
    <header class="top panel">
      <h1>Networks</h1>
      <span class="muted">Every network netscan has scanned. Each keeps its own devices, names and history.</span>
    </header>
    <div v-if="app.overview?.currentError" class="panel note">{{ app.overview.currentError }}</div>
    <div class="grid">
      <article v-for="n in app.overview?.networks ?? []" :key="n.id" class="card panel" :class="{ chosen: n.id === app.networkId }">
        <div class="head">
          <div v-if="editing !== n.id" class="name">
            <h2>{{ n.label }}</h2>
            <button class="btn ghost icon small" :aria-label="`Rename ${n.label}`" @click="edit(n)"><Icon name="pencil" :size="14" /></button>
          </div>
          <input v-else v-model="draft" class="input" :placeholder="n.net" maxlength="64" aria-label="Network name" autofocus @keydown.enter="save(n)" @keydown.esc="editing = ''" @blur="save(n)" />
          <span v-if="n.current" class="chip">connected</span>
        </div>
        <div class="mono muted">{{ n.net }}<template v-if="n.gateway"> · gw {{ n.gateway }}</template></div>
        <dl>
          <div><dt>Devices</dt><dd>{{ n.devices }}</dd></div>
          <div><dt>Online</dt><dd>{{ n.online }}</dd></div>
          <div><dt>Ignored</dt><dd>{{ n.ignored }}</dd></div>
          <div><dt>Scans</dt><dd>{{ n.scans }}</dd></div>
        </dl>
        <div class="muted">Last scan {{ n.lastScan ? `${shortTime(n.lastScan)} (${ago(n.lastScan)})` : 'never' }}</div>
        <label class="check">
          <input type="checkbox" :checked="n.skip" @change="skip(n, ($event.target as HTMLInputElement).checked)" />
          Do not scan ignored devices at all
        </label>
        <div class="actions">
          <button class="btn" @click="open(n, 'devices')"><Icon name="devices" />Devices</button>
          <button class="btn" @click="open(n, 'history')"><Icon name="history" />History</button>
        </div>
      </article>
    </div>
    <IpGrid v-if="chosen" :net="chosen.net" :devices="app.devices" :gateway="chosen.gateway" />
  </div>
</template>

<style scoped>
.view {
  display: flex;
  flex-direction: column;
  gap: var(--gap);
  height: 100%;
  overflow: auto;
}
.top {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 14px 18px;
}
h1 {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
}
.note {
  padding: 10px 14px;
}
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
  gap: var(--gap);
}
.card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 16px;
}
.card.chosen {
  border-color: #2b4f7c;
}
.head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  min-height: 34px;
}
.name {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
}
h2 {
  margin: 0;
  font-size: 16px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
dl {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  margin: 4px 0;
  border: 1px solid var(--line-soft);
}
dl div {
  padding: 8px 10px;
  border-right: 1px solid var(--line-soft);
}
dl div:last-child {
  border-right: 0;
}
dt {
  color: var(--muted);
  font-size: 12px;
}
dd {
  margin: 0;
  font-size: 18px;
  font-weight: 600;
}
.actions {
  display: flex;
  gap: 8px;
}
.actions .btn {
  flex: 1;
}
</style>
