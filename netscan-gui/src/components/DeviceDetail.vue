<script setup lang="ts">
// Detailansicht des gewählten Geräts: eigener Name, Adressen, offene Ports, Aktionen.
import { computed, nextTick, ref, watch } from 'vue'
import Icon from './Icon.vue'
import { api } from '../api'
import { ago, label, serviceName, shortTime, vendorLabel } from '../logic'
import { openMenuAt } from '../menu'
import { deviceMenu } from '../deviceMenu'
import { app, setAlias, setIgnored, testDevice, wake } from '../state'
import type { DeviceRow } from '../types'

const props = defineProps<{ device: DeviceRow }>()
const alias = ref(props.device.alias)
const aliasInput = ref<HTMLInputElement>()
watch(
  () => props.device,
  (d) => (alias.value = d.alias),
)
watch(
  () => app.focusAlias,
  async () => {
    await nextTick()
    aliasInput.value?.focus()
    aliasInput.value?.select()
  },
)

async function saveAlias() {
  if (alias.value.trim() === props.device.alias) return
  if (!(await setAlias(props.device.key, alias.value))) alias.value = props.device.alias
}

const run = computed(() => (app.ports?.key === props.device.key ? app.ports : null))
const service = serviceName
const progress = computed(() => (run.value && run.value.total ? Math.round((run.value.done / run.value.total) * 100) : 0))

const ports = ref<HTMLButtonElement>()
function portMenu() {
  const scan = deviceMenu(props.device).find((m) => m.label === 'Scan ports')
  if (ports.value && scan?.children) openMenuAt(ports.value, scan.children)
}
</script>

<template>
  <aside class="detail panel" aria-label="Device details">
    <header>
      <div style="min-width: 0">
        <div class="faint" style="font-size: 12px">Device</div>
        <h2>{{ label(device) || device.ip || device.mac }}</h2>
        <div class="muted">{{ vendorLabel(device) }}<template v-if="device.firstSeen"> · first seen {{ shortTime(device.firstSeen) }}</template></div>
      </div>
      <button class="btn ghost icon" aria-label="Close details" @click="app.selectedKey = ''"><Icon name="close" /></button>
    </header>

    <div v-if="device.conflict" class="conflict-note" role="alert">
      <b>! IP conflict</b> – another device answers on {{ device.ip }} too. Check the device list for the second MAC.
    </div>

    <label class="field">
      <span class="faint">Own name</span>
      <input ref="aliasInput" v-model="alias" class="input" placeholder="e.g. Printer hallway" maxlength="64" @keydown.enter="saveAlias" @blur="saveAlias" />
    </label>

    <dl>
      <dt>IPv4</dt>
      <dd class="mono">{{ device.ip ?? '–' }}</dd>
      <template v-if="device.ip6.length">
        <dt>IPv6</dt>
        <dd class="mono wrap">
          <span v-for="a in device.ip6" :key="a">{{ a }}</span>
        </dd>
      </template>
      <dt>MAC</dt>
      <dd class="mono">{{ device.mac ?? '–' }}<span v-if="device.randomMac" class="chip" style="margin-left: 6px">random</span></dd>
      <template v-if="device.name && device.alias">
        <dt>Found name</dt>
        <dd>{{ device.name }}</dd>
      </template>
      <dt>Status</dt>
      <dd>{{ device.online ? 'online' : 'offline' }}<span v-if="!device.online && device.lastSeen" class="muted"> · seen {{ ago(device.lastSeen) }}</span></dd>
      <template v-if="device.rttMs != null">
        <dt>Response</dt>
        <dd class="mono">{{ device.rttMs.toFixed(1) }} ms</dd>
      </template>
    </dl>

    <section class="ports">
      <div class="row">
        <span class="faint">Open ports</span>
        <button ref="ports" class="btn small" :disabled="!device.ip" @click="portMenu"><Icon name="ports" :size="14" />Scan…</button>
      </div>
      <template v-if="run">
        <div v-if="run.running" class="bar" role="progressbar" :aria-valuenow="progress" aria-valuemin="0" aria-valuemax="100">
          <span :style="{ width: progress + '%' }" />
        </div>
        <div v-if="run.running" class="muted">Checked {{ run.done }} of {{ run.total || '…' }} · <button class="link" @click="api.cancelPorts()">stop</button></div>
        <div v-else-if="run.error" class="err">{{ run.error }}</div>
        <div v-else class="muted">{{ run.cancelled ? 'Stopped' : 'Done' }}: {{ run.open.length }} open</div>
        <ul v-if="run.open.length">
          <li v-for="o in run.open" :key="o.port"><span class="mono">{{ o.port }}</span><span class="muted">{{ o.service }}</span></li>
        </ul>
      </template>
      <template v-else-if="device.openPorts.length">
        <ul>
          <li v-for="p in device.openPorts" :key="p"><span class="mono">{{ p }}</span><span class="muted">{{ service(p) }}</span></li>
        </ul>
        <div class="faint" style="font-size: 12px">checked {{ ago(device.portsChecked) }}</div>
      </template>
      <div v-else class="faint">{{ device.portsChecked ? 'none open' : 'not checked yet' }}</div>
    </section>

    <div class="actions">
      <button class="btn" :disabled="!device.ip || app.scan.running" title="Does it answer? Which ports are open?" @click="testDevice(device)"><Icon name="test" />Test</button>
      <button class="btn" :disabled="!device.mac" @click="wake(device)"><Icon name="power" />Wake on LAN</button>
      <button v-if="!device.ignored" class="btn" :disabled="device.own" @click="setIgnored([device.key], true)"><Icon name="eyeOff" />Ignore</button>
      <button v-else class="btn" @click="setIgnored([device.key], false)"><Icon name="eye" />Stop ignoring</button>
    </div>
  </aside>
</template>

<style scoped>
.conflict-note {
  border: 1px solid var(--gone);
  border-left-width: 3px;
  padding: 8px 10px;
  color: var(--text);
}
.conflict-note b {
  color: var(--gone);
}
.detail {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 16px;
  overflow: auto;
}
header {
  display: flex;
  justify-content: space-between;
  gap: 8px;
}
h2 {
  margin: 2px 0;
  font-size: 17px;
  overflow-wrap: anywhere;
}
.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
dl {
  display: grid;
  grid-template-columns: 84px minmax(0, 1fr);
  gap: 8px 12px;
  margin: 0;
}
dt {
  color: var(--muted);
}
dd {
  margin: 0;
}
.wrap {
  display: flex;
  flex-direction: column;
  overflow-wrap: anywhere;
}
.ports {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-top: 12px;
  border-top: 1px solid var(--line-soft);
}
.row {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
ul {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
li {
  display: flex;
  gap: 12px;
}
li .mono {
  min-width: 48px;
}
.bar {
  height: 4px;
  background: var(--line);
}
.bar span {
  display: block;
  height: 100%;
  background: var(--added);
}
.link {
  all: unset;
  color: var(--accent-text);
  cursor: pointer;
  text-decoration: underline;
}
.err {
  color: #f0a27a;
}
.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: auto;
}
.actions .btn {
  flex: 1 1 120px;
}
</style>
