<script setup lang="ts">
// Erwartete Geräte: Name + IP vom Zettel eintragen, scannen, Ergebnis ablesen.
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import Icon from '../components/Icon.vue'
import { api } from '../api'
import { ago, expectStatusLabel, isIpv4, shortTime } from '../logic'
import { app, attempt, copy, currentNetwork, loadExpected, runScan, toast } from '../state'
import type { ExpectedRow } from '../types'

const net = computed(() => currentNetwork())
const prefix = computed(() => {
  const base = net.value?.net.split('/')[0] ?? ''
  return base ? base.split('.').slice(0, 3).join('.') + '.' : ''
})

const name = ref('')
const ip = ref('')
const mac = ref('')
const note = ref('')
const error = ref('')
const nameInput = ref<HTMLInputElement>()

watch(prefix, (p) => {
  if (!ip.value) ip.value = p
}, { immediate: true })

async function add() {
  error.value = ''
  if (!name.value.trim()) return (error.value = 'Enter a name.')
  if (!isIpv4(ip.value.trim())) return (error.value = `${ip.value} is not an IPv4 address.`)
  try {
    app.expected = await api.expectAdd(app.networkId, name.value, ip.value.trim(), mac.value.trim(), note.value)
    name.value = ''
    mac.value = ''
    note.value = ''
    ip.value = prefix.value
    nameInput.value?.focus()
  } catch (e) {
    error.value = String(e)
  }
}

async function remove(e: ExpectedRow) {
  const list = await attempt(() => api.expectRemove(app.networkId, e.name))
  if (list) app.expected = list
}

/** Scan, danach zeigt die Liste das Ergebnis (runScan lädt sie neu). */
async function check() {
  await runScan({ rangeFrom: '', rangeTo: '', skipKnown: false })
}

// „Warten bis da“: alle 15 s scannen, bis kein Eintrag mehr fehlt.
const waiting = ref(false)
let timer: number | undefined
const missing = computed(() => app.expected.filter((e) => e.status === 'missing').length)
async function waitLoop() {
  if (!waiting.value) return
  await check()
  if (missing.value === 0) {
    waiting.value = false
    toast('All expected devices were found.')
    return
  }
  timer = window.setTimeout(waitLoop, 15000)
}
function toggleWait() {
  waiting.value = !waiting.value
  window.clearTimeout(timer)
  if (waiting.value) waitLoop()
}
onUnmounted(() => window.clearTimeout(timer))

function showDevice(key: string | null) {
  if (!key) return
  app.selectedKey = key
  app.view = 'devices'
}

onMounted(loadExpected)
watch(() => app.networkId, loadExpected)

const order: Record<ExpectedRow['status'], number> = { conflict: 0, taken: 1, elsewhere: 2, missing: 3, ok: 4 }
const rows = computed(() => [...app.expected].sort((a, b) => order[a.status] - order[b.status] || a.name.localeCompare(b.name)))
</script>

<template>
  <div class="view">
    <header class="top panel">
      <div>
        <h1>Expected</h1>
        <span class="muted">New devices with a fixed IP: enter what the note says, scan, and see whether it is right.</span>
      </div>
      <div class="buttons">
        <button class="btn" :class="{ active: waiting }" :disabled="!app.expected.length" @click="toggleWait">
          <Icon :name="waiting ? 'stop' : 'history'" />{{ waiting ? `Waiting … (${missing} missing)` : 'Wait until found' }}
        </button>
        <button class="btn primary" :disabled="app.scan.running || !app.expected.length" @click="check"><Icon name="scan" />Check now</button>
      </div>
    </header>

    <form class="panel add" @submit.prevent="add">
      <label><span class="faint">Name</span><input ref="nameInput" v-model="name" class="input" placeholder="HV-Server 3" maxlength="64" required /></label>
      <label><span class="faint">Expected IP</span><input v-model="ip" class="input mono" :placeholder="prefix + '47'" inputmode="decimal" required /></label>
      <label><span class="faint">MAC (optional, type plate)</span><input v-model="mac" class="input mono" placeholder="3c:ec:ef:…" /></label>
      <label class="wide"><span class="faint">Note</span><input v-model="note" class="input" placeholder="Rack 2, from Jan" maxlength="200" /></label>
      <button class="btn primary" type="submit"><Icon name="expect" />Add</button>
      <p v-if="error" class="err" role="alert">{{ error }}</p>
    </form>

    <section class="panel list">
      <p v-if="!rows.length" class="empty muted">Nothing expected. Add a device above – press Enter to save.</p>
      <table v-else>
        <thead>
          <tr><th>State</th><th>Name</th><th>Expected IP</th><th>Found</th><th>Note</th><th>Added</th><th /></tr>
        </thead>
        <tbody>
          <tr v-for="e in rows" :key="e.name" :class="'tone-' + expectStatusLabel(e.status).tone">
            <td class="state">
              <span class="glyph" aria-hidden="true">{{ expectStatusLabel(e.status).glyph }}</span>{{ expectStatusLabel(e.status).text }}
            </td>
            <td><b>{{ e.name }}</b><div v-if="e.mac" class="mono faint">{{ e.mac }}</div></td>
            <td class="mono"><button class="link" title="Copy" @click="copy(e.ip)">{{ e.ip }}</button></td>
            <td>
              <template v-if="e.status === 'elsewhere'">
                at <button class="link mono" title="Copy" @click="copy(e.matchIp!)">{{ e.matchIp }}</button>
                ·
                <button class="link" @click="showDevice(e.matchKey)">{{ e.matchLabel || 'device' }}</button>
                <div class="faint">check the note – wrong digit?</div>
              </template>
              <template v-else-if="e.status === 'taken'">
                used by <button class="link" @click="showDevice(e.matchKey)">{{ e.matchLabel || e.matchKey }}</button>
              </template>
              <template v-else-if="e.status === 'ok'">
                <button class="link" @click="showDevice(e.matchKey)">{{ e.matchLabel || e.matchKey }}</button>
                <span v-if="e.done" class="faint"> · confirmed {{ ago(e.done) }}</span>
              </template>
              <template v-else-if="e.status === 'conflict'">several devices answer on this IP</template>
              <span v-else class="faint">–</span>
            </td>
            <td class="muted">{{ e.note }}</td>
            <td class="faint">{{ shortTime(e.created) }}</td>
            <td class="end"><button class="btn ghost icon small" :aria-label="`Remove ${e.name}`" @click="remove(e)"><Icon name="close" :size="14" /></button></td>
          </tr>
        </tbody>
      </table>
    </section>
  </div>
</template>

<style scoped>
.top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 14px 18px;
}
h1 {
  font-size: 20px;
  margin: 0 0 2px;
}
.buttons {
  display: flex;
  gap: 8px;
}
.btn.active {
  border-color: var(--accent);
}
.add {
  display: grid;
  grid-template-columns: 1.2fr 1fr 1fr 1.4fr auto;
  gap: 10px;
  align-items: end;
  padding: 14px 16px;
}
.add label {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.add .err {
  grid-column: 1 / -1;
  margin: 0;
  color: #f0a27a;
}
.list {
  flex: 1;
  overflow: auto;
}
.empty {
  padding: 24px;
  text-align: center;
}
table {
  width: 100%;
  border-collapse: collapse;
}
th {
  text-align: left;
  font-weight: 500;
  color: var(--faint);
  padding: 10px 12px;
  border-bottom: 1px solid var(--line);
}
td {
  padding: 10px 12px;
  border-bottom: 1px solid var(--line-soft);
  vertical-align: top;
}
.state {
  white-space: nowrap;
}
.state .glyph {
  display: inline-block;
  min-width: 16px;
  margin-right: 6px;
  text-align: center;
  font-weight: 700;
}
.tone-ok .state {
  color: var(--online);
}
.tone-warn .state {
  color: #e2b93b;
}
.tone-bad .state {
  color: var(--gone);
}
.tone-wait .state {
  color: var(--muted);
}
.link {
  all: unset;
  color: var(--accent-text);
  cursor: pointer;
}
.link:hover {
  text-decoration: underline;
}
.end {
  text-align: right;
}
</style>
