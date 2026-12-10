<script setup lang="ts">
// Verlauf pro Netz: Geräte pro Scan als Balken, Liste der Scans mit Änderungen,
// Details eines Scans und Sprung in den Vergleich.
import { computed, ref, watch } from 'vue'
import Icon from '../components/Icon.vue'
import { api } from '../api'
import { label, shortTime, vendorLabel } from '../logic'
import { app, attempt, selectNetwork } from '../state'
import type { Comparison, HistoryEntry, SnapshotInfo } from '../types'

const entries = ref<HistoryEntry[]>([])
const picked = ref(0)
const diff = ref<Comparison | null>(null)
const snapshot = ref<SnapshotInfo | null>(null)
const hover = ref<number | null>(null)

async function load() {
  snapshot.value = null
  diff.value = null
  entries.value = (await attempt(() => api.historyList(app.networkId))) ?? []
  picked.value = 0
}
watch(() => app.networkId, load, { immediate: true })

watch([picked, entries], async () => {
  diff.value = null
  const e = entries.value[picked.value]
  if (e && entries.value[picked.value + 1]) {
    diff.value = (await attempt(() => api.compare(app.networkId, picked.value + 1, picked.value))) ?? null
  }
})

const chrono = computed(() => [...entries.value].reverse())
const max = computed(() => Math.max(1, ...entries.value.map((e) => e.devices)))
const ticks = computed(() => {
  const step = max.value > 40 ? 20 : max.value > 15 ? 10 : 5
  const out: number[] = []
  for (let v = step; v <= max.value; v += step) out.push(v)
  return out
})
const current = computed(() => entries.value[picked.value] ?? null)

async function showDevices() {
  snapshot.value = (await attempt(() => api.historySnapshot(app.networkId, picked.value))) ?? null
}
function compare() {
  app.comparePick = { networkId: app.networkId, before: picked.value + 1, after: picked.value }
  app.view = 'compare'
}
</script>

<template>
  <div class="view">
    <header class="top panel">
      <div>
        <h1>History</h1>
        <span class="muted">Every full scan is saved per network. Pick a network, then a scan.</span>
      </div>
      <div class="segmented" role="group" aria-label="Network">
        <button v-for="n in app.overview?.networks ?? []" :key="n.id" :aria-pressed="n.id === app.networkId" @click="selectNetwork(n.id)">
          {{ n.label }} <span class="faint">{{ n.scans }}</span>
        </button>
      </div>
    </header>

    <div v-if="!entries.length" class="panel empty">No saved scans for this network yet. Full scans are saved automatically.</div>
    <template v-else>
      <section class="panel chart-box">
        <div class="chart-head">
          <span>Devices found per scan</span>
          <span class="muted">{{ shortTime(chrono[0].time) }} – {{ shortTime(chrono[chrono.length - 1].time) }}</span>
        </div>
        <div class="chart" role="group" aria-label="Devices per scan; select a bar to open that scan">
          <div v-for="t in ticks" :key="t" class="grid" :style="{ bottom: (t / max) * 100 + '%' }" aria-hidden="true"><span>{{ t }}</span></div>
          <button
            v-for="e in chrono"
            :key="e.index"
            class="bar"
            :class="{ on: e.index === picked, weak: !!e.note }"
            :style="{ height: (e.devices / max) * 100 + '%' }"
            :aria-label="`${shortTime(e.time)}: ${e.devices} devices`"
            :aria-pressed="e.index === picked"
            @click="picked = e.index"
            @mouseenter="hover = e.index"
            @mouseleave="hover = null"
            @focus="hover = e.index"
            @blur="hover = null"
          >
            <span v-if="e.index === 0 || hover === e.index" class="val">{{ e.devices }}</span>
            <span v-if="hover === e.index" class="tip" role="tooltip">
              {{ shortTime(e.time) }}<br />{{ e.devices }} devices
              <template v-if="e.changes"><br />+{{ e.changes.added }} −{{ e.changes.gone }} ↔{{ e.changes.moved }}</template>
              <template v-if="e.note"><br />{{ e.note }}</template>
            </span>
          </button>
        </div>
      </section>

      <div class="body">
        <div class="panel table-box">
          <table class="t" style="min-width: 560px">
            <thead>
              <tr>
                <th scope="col" style="width: 28%">Scan</th>
                <th scope="col" style="width: 12%">Devices</th>
                <th scope="col" style="width: 12%">Added</th>
                <th scope="col" style="width: 12%">Gone</th>
                <th scope="col" style="width: 14%">IP changed</th>
                <th scope="col" style="width: 22%">Note</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="e in entries" :key="e.index" tabindex="0" :class="{ selected: e.index === picked }" @click="picked = e.index" @keydown.enter="picked = e.index">
                <td>{{ shortTime(e.time) }}</td>
                <td>{{ e.devices }}</td>
                <td><span v-if="e.changes?.added"><span class="glyph added" aria-hidden="true">+</span> {{ e.changes.added }}</span><span v-else class="faint">–</span></td>
                <td><span v-if="e.changes?.gone"><span class="glyph gone" aria-hidden="true">−</span> {{ e.changes.gone }}</span><span v-else class="faint">–</span></td>
                <td><span v-if="e.changes?.moved"><span class="glyph moved" aria-hidden="true">↔</span> {{ e.changes.moved }}</span><span v-else class="faint">–</span></td>
                <td class="muted">{{ e.index === 0 ? 'latest' : e.note }}</td>
              </tr>
            </tbody>
          </table>
        </div>

        <aside v-if="current" class="panel side" aria-label="Selected scan">
          <div>
            <div class="faint" style="font-size: 12px">Selected scan</div>
            <h2>{{ shortTime(current.time) }}</h2>
            <div class="muted">{{ current.devices }} devices<template v-if="entries[picked + 1]"> · against {{ shortTime(entries[picked + 1].time) }}</template></div>
          </div>
          <div v-if="diff" class="changes">
            <template v-if="diff.added.length">
              <div><span class="glyph added" aria-hidden="true">+</span> Added</div>
              <span v-for="d in diff.added" :key="d.key" class="mono item">{{ label(d) || vendorLabel(d) }} · {{ d.ip }}</span>
            </template>
            <template v-if="diff.gone.length">
              <div><span class="glyph gone" aria-hidden="true">−</span> Gone</div>
              <span v-for="d in diff.gone" :key="d.key" class="mono item">{{ label(d) || vendorLabel(d) }} · {{ d.ip }}</span>
            </template>
            <template v-if="diff.moved.length">
              <div><span class="glyph moved" aria-hidden="true">↔</span> IP changed</div>
              <span v-for="m in diff.moved" :key="m.after.key" class="mono item">{{ label(m.after) || vendorLabel(m.after) }} · {{ m.before.ip }} → {{ m.after.ip }}</span>
            </template>
            <span v-if="!diff.added.length && !diff.gone.length && !diff.moved.length" class="muted">No changes.</span>
          </div>
          <div v-else-if="!entries[picked + 1]" class="muted">Oldest saved scan – nothing to compare with.</div>
          <div class="actions">
            <button class="btn" @click="showDevices"><Icon name="devices" />Devices</button>
            <button class="btn primary" :disabled="entries.length < 2" @click="compare"><Icon name="compare" />Compare…</button>
          </div>
        </aside>
      </div>

      <section v-if="snapshot" class="panel snap">
        <div class="chart-head">
          <span>Devices in scan {{ shortTime(snapshot.time) }} · {{ snapshot.devices.length }}</span>
          <button class="btn ghost icon small" aria-label="Close" @click="snapshot = null"><Icon name="close" /></button>
        </div>
        <div class="table-box">
          <table class="t">
            <thead>
              <tr><th scope="col" style="width: 34%">Name</th><th scope="col" style="width: 20%">IP</th><th scope="col" style="width: 24%">MAC</th><th scope="col" style="width: 22%">Vendor</th></tr>
            </thead>
            <tbody>
              <tr v-for="d in snapshot.devices" :key="d.key">
                <td>{{ label(d) || '–' }}</td>
                <td class="mono">{{ d.ip ?? '–' }}</td>
                <td class="mono">{{ d.mac ?? '–' }}</td>
                <td>{{ vendorLabel(d) }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>
    </template>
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
  flex-wrap: wrap;
  align-items: flex-end;
  justify-content: space-between;
  gap: 12px;
  padding: 14px 18px;
}
h1 {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
}
h2 {
  margin: 2px 0;
  font-size: 17px;
}
.empty {
  padding: 40px;
  text-align: center;
  color: var(--muted);
}
.chart-box {
  padding: 14px 18px 18px;
}
.chart-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
  margin-bottom: 14px;
}
.chart {
  position: relative;
  height: 140px;
  display: flex;
  align-items: flex-end;
  gap: 2px;
  padding-left: 28px;
  border-bottom: 1px solid #3a404c;
}
.grid {
  position: absolute;
  left: 0;
  right: 0;
  border-top: 1px dashed var(--line);
}
.grid span {
  position: absolute;
  left: 0;
  top: -8px;
  font-size: 11px;
  color: var(--faint);
}
.bar {
  position: relative;
  flex: 1;
  min-width: 6px;
  border: 0;
  padding: 0;
  border-radius: 4px 4px 0 0;
  background: #2f5f99;
  cursor: pointer;
}
.bar:hover,
.bar.on {
  background: var(--added);
}
.bar.weak {
  opacity: 0.55;
}
.val {
  position: absolute;
  top: -18px;
  left: 0;
  right: 0;
  text-align: center;
  font-size: 12px;
  color: var(--text);
}
.tip {
  position: absolute;
  bottom: calc(100% + 22px);
  left: 50%;
  transform: translateX(-50%);
  z-index: 3;
  padding: 6px 10px;
  white-space: nowrap;
  text-align: left;
  font-size: 12px;
  color: var(--text);
  background: rgba(28, 32, 41, 0.98);
  border: 1px solid var(--line);
  pointer-events: none;
}
.body {
  display: flex;
  flex-wrap: wrap;
  gap: var(--gap);
  align-items: flex-start;
}
.body .table-box {
  flex: 999 1 520px;
}
.side {
  flex: 1 1 300px;
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 16px;
}
.changes {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.changes .item {
  padding-left: 18px;
}
.actions {
  display: flex;
  gap: 8px;
}
.actions .btn {
  flex: 1;
}
.snap {
  padding: 14px 18px;
}
</style>
