<script setup lang="ts">
// Vergleichsmodus: zwei gespeicherte Scans eines Netzes (oder ein frischer Scan gegen einen alten).
import { computed, ref, watch } from 'vue'
import Icon from '../components/Icon.vue'
import { api } from '../api'
import { label, shortTime, vendorLabel } from '../logic'
import { app, attempt, runScan, selectNetwork } from '../state'
import type { Comparison, DeviceRow, HistoryEntry } from '../types'

const entries = ref<HistoryEntry[]>([])
const before = ref(1)
const after = ref(0)
const result = ref<Comparison | null>(null)
const onlyChanges = ref(true)
const sideBySide = ref(false)

async function loadEntries() {
  entries.value = (await attempt(() => api.historyList(app.networkId))) ?? []
  const pick = app.comparePick
  if (pick && pick.networkId === app.networkId) {
    before.value = pick.before
    after.value = pick.after
    app.comparePick = null
  } else {
    after.value = 0
    before.value = Math.min(1, entries.value.length - 1)
  }
}
watch(() => app.networkId, loadEntries, { immediate: true })

watch([before, after, entries], async () => {
  result.value = null
  if (entries.value.length < 2 || before.value === after.value) return
  if (!entries.value[before.value] || !entries.value[after.value]) return
  result.value = (await attempt(() => api.compare(app.networkId, before.value, after.value))) ?? null
})

function swap() {
  ;[before.value, after.value] = [after.value, before.value]
}

async function scanNow() {
  const s = await runScan({ rangeFrom: '', rangeTo: '', skipKnown: false, noHistory: false })
  if (!s?.complete) return
  const keepBefore = entries.value[before.value]?.time
  await loadEntries()
  after.value = 0
  const i = entries.value.findIndex((e) => e.time === keepBefore)
  before.value = i > 0 ? i : Math.min(1, entries.value.length - 1)
}

type Kind = 'added' | 'gone' | 'moved' | 'same'
interface Line {
  kind: Kind
  d: DeviceRow
  ipBefore?: string | null
}
const lines = computed<Line[]>(() => {
  const r = result.value
  if (!r) return []
  const out: Line[] = [
    ...r.added.map((d) => ({ kind: 'added' as const, d })),
    ...r.gone.map((d) => ({ kind: 'gone' as const, d })),
    ...r.moved.map((m) => ({ kind: 'moved' as const, d: m.after, ipBefore: m.before.ip })),
  ]
  if (!onlyChanges.value) out.push(...r.unchanged.map((d) => ({ kind: 'same' as const, d })))
  return out
})
const leftLines = computed(() => lines.value.filter((l) => l.kind !== 'added'))
const rightLines = computed(() => lines.value.filter((l) => l.kind !== 'gone'))

const NAMES: Record<Kind, string> = { added: 'Added', gone: 'Gone', moved: 'IP changed', same: 'Unchanged' }
const GLYPH: Record<Kind, string> = { added: '+', gone: '−', moved: '↔', same: '=' }
</script>

<template>
  <div class="view">
    <header class="top panel">
      <h1>Compare</h1>
      <span class="muted">Two scans of the same network – or a fresh scan against a saved one.</span>
    </header>

    <div class="pickers panel">
      <label class="field">
        <span class="faint">Network</span>
        <select class="input" :value="app.networkId" @change="selectNetwork(($event.target as HTMLSelectElement).value)">
          <option v-for="n in app.overview?.networks ?? []" :key="n.id" :value="n.id">{{ n.label }} · {{ n.net }}</option>
        </select>
      </label>
      <label class="field">
        <span class="faint">Before</span>
        <select v-model.number="before" class="input">
          <option v-for="e in entries" :key="e.index" :value="e.index">{{ shortTime(e.time) }} · {{ e.devices }} devices</option>
        </select>
      </label>
      <button class="btn icon" aria-label="Swap before and after" title="Swap" @click="swap"><Icon name="swap" /></button>
      <label class="field">
        <span class="faint">After</span>
        <select v-model.number="after" class="input">
          <option v-for="e in entries" :key="e.index" :value="e.index">{{ shortTime(e.time) }} · {{ e.devices }} devices</option>
        </select>
      </label>
      <button class="btn primary" :disabled="app.scan.running || !app.overview?.current || app.overview.current.id !== app.networkId" :title="app.overview?.current?.id !== app.networkId ? 'Only the connected network can be scanned' : ''" @click="scanNow">
        <Icon name="scan" />{{ app.scan.running ? `Scanning … ${app.scan.found}` : 'Scan now' }}
      </button>
    </div>

    <div v-if="entries.length < 2" class="panel empty">This network needs at least two saved scans to compare. Run another scan.</div>
    <div v-else-if="before === after" class="panel empty">Choose two different scans.</div>
    <template v-else-if="result">
      <div class="tiles">
        <div class="tile panel"><span><span class="glyph added" aria-hidden="true">+</span> Added</span><b>{{ result.added.length }}</b></div>
        <div class="tile panel"><span><span class="glyph gone" aria-hidden="true">−</span> Gone</span><b>{{ result.gone.length }}</b></div>
        <div class="tile panel"><span><span class="glyph moved" aria-hidden="true">↔</span> IP changed</span><b>{{ result.moved.length }}</b></div>
        <div class="tile panel"><span><span class="glyph faint" aria-hidden="true">=</span> Unchanged</span><b>{{ result.unchanged.length }}</b></div>
      </div>

      <div class="options">
        <label class="check"><input v-model="onlyChanges" type="checkbox" />Only changes</label>
        <div class="segmented" role="group" aria-label="Layout">
          <button :aria-pressed="!sideBySide" @click="sideBySide = false">One list</button>
          <button :aria-pressed="sideBySide" @click="sideBySide = true">Side by side</button>
        </div>
      </div>

      <div v-if="!lines.length" class="panel empty">No changes between {{ shortTime(result.before) }} and {{ shortTime(result.after) }}.</div>

      <div v-else-if="!sideBySide" class="panel table-box">
        <table class="t" style="min-width: 640px">
          <thead>
            <tr>
              <th scope="col" style="width: 16%">Change</th>
              <th scope="col" style="width: 24%">Name</th>
              <th scope="col" style="width: 20%">IP</th>
              <th scope="col" style="width: 22%">MAC</th>
              <th scope="col" style="width: 18%">Vendor</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="l in lines" :key="l.kind + l.d.key" :class="{ dim: l.kind === 'same' }">
              <td><span :class="['glyph', l.kind]" aria-hidden="true">{{ GLYPH[l.kind] }}</span> {{ NAMES[l.kind] }}</td>
              <td>{{ label(l.d) || '–' }}</td>
              <td class="mono"><template v-if="l.kind === 'moved'"><span class="faint">{{ l.ipBefore }}</span> → </template>{{ l.d.ip ?? '–' }}</td>
              <td class="mono">{{ l.d.mac ?? '–' }}</td>
              <td>{{ vendorLabel(l.d) }}</td>
            </tr>
          </tbody>
        </table>
      </div>

      <div v-else class="sides">
        <div v-for="side in [{ title: 'Before', time: result.before, rows: leftLines }, { title: 'After', time: result.after, rows: rightLines }]" :key="side.title" class="panel table-box">
          <div class="side-head">{{ side.title }} · {{ shortTime(side.time) }}</div>
          <table class="t">
            <thead>
              <tr><th scope="col" style="width: 12%"><span class="sr-only">Change</span></th><th scope="col" style="width: 44%">Name</th><th scope="col" style="width: 44%">IP</th></tr>
            </thead>
            <tbody>
              <tr v-for="l in side.rows" :key="l.kind + l.d.key" :class="{ dim: l.kind === 'same' }">
                <td><span :class="['glyph', l.kind]" :title="NAMES[l.kind]">{{ GLYPH[l.kind] }}</span><span class="sr-only">{{ NAMES[l.kind] }}</span></td>
                <td>{{ label(l.d) || vendorLabel(l.d) }}</td>
                <td class="mono">{{ side.title === 'Before' && l.kind === 'moved' ? l.ipBefore : l.d.ip }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>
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
  flex-direction: column;
  gap: 2px;
  padding: 14px 18px;
}
h1 {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
}
.pickers {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: 10px;
  padding: 14px 16px;
}
.field {
  flex: 1 1 180px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.empty {
  padding: 40px;
  text-align: center;
  color: var(--muted);
}
.tiles {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
  gap: var(--gap);
}
.tile {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 12px 16px;
  color: var(--text-2);
}
.tile b {
  font-size: 26px;
  font-weight: 600;
  color: var(--text);
}
.options {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}
.sides {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--gap);
}
@media (max-width: 760px) {
  .sides {
    grid-template-columns: minmax(0, 1fr);
  }
}
.side-head {
  padding: 10px 12px;
  font-weight: 600;
  border-bottom: 1px solid var(--line);
}
.glyph.same {
  color: var(--faint);
}
</style>
