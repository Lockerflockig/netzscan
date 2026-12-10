<script setup lang="ts">
// Einstellungen: Aussehen (Transparenz), Seitenleiste, eigene Port-Kategorien, Infos.
import { computed, onMounted, ref } from 'vue'
import Icon from '../components/Icon.vue'
import { api, message } from '../api'
import { formatPorts, glassHint, MUTED_COLOR, parsePorts, TEXT_COLOR } from '../logic'
import { app, attempt, loadCategories, loadDevices, loadOverview, settings, toast, type Transparency } from '../state'
import type { ImportReport, Info } from '../types'

// Automatischer Scan
const intervals = [
  { value: 0, label: 'Off' },
  { value: 60, label: 'every minute' },
  { value: 120, label: 'every 2 minutes' },
  { value: 300, label: 'every 5 minutes' },
  { value: 900, label: 'every 15 minutes' },
]

// Export / Import (Dateiauswahl im Systemdialog)
const withHistory = ref(false)
const pending = ref<{ path: string; report: ImportReport } | null>(null)
async function doExport() {
  const n = await attempt(() => api.exportData(withHistory.value))
  if (n != null) toast(`Exported ${n} devices.`)
}
async function preview() {
  pending.value = (await attempt(() => api.importData(true))) ?? null
}
async function doImport() {
  if (!pending.value) return
  const res = await attempt(() => api.importData(false, pending.value!.path))
  pending.value = null
  if (!res) return
  const r = res.report
  toast(`Imported: ${r.devices_added} new devices, ${r.devices_merged} merged, ${r.expected_added} expected, ${r.filters_added} filters.`)
  await loadOverview()
  await loadDevices()
  await loadCategories()
}

const info = ref<Info | null>(null)
onMounted(async () => {
  info.value = (await attempt(() => api.info())) ?? null
})

const modes: { value: Transparency; title: string; text: string }[] = [
  { value: 'off', title: 'Off', text: 'Solid window.' },
  { value: 'background', title: 'Background only', text: 'The window background disappears, panels stay solid.' },
  { value: 'glass', title: 'Glass panels', text: 'Background clear, panels like frosted glass (tinted).' },
  { value: 'clear', title: 'See-through', text: 'Everything clear: panels only keep their frame. Pick text colours that suit your desktop.' },
]
function resetColors() {
  settings.textColor = TEXT_COLOR
  settings.mutedColor = MUTED_COLOR
}

// Eigene Port-Kategorien bearbeiten (eingebaute bleiben fest).
interface Draft {
  name: string
  ports: string
}
const drafts = ref<Draft[]>([])
function reset() {
  drafts.value = app.categories.filter((c) => c.custom).map((c) => ({ name: c.name, ports: formatPorts(c.ports) }))
}
onMounted(async () => {
  await loadCategories()
  reset()
})
const builtin = computed(() => app.categories.filter((c) => !c.custom))
function problem(d: Draft): string {
  if (!/^[a-z0-9_-]{1,32}$/.test(d.name.trim().toLowerCase())) return 'name: a-z, 0-9, - and _ (max. 32)'
  try {
    parsePorts(d.ports)
  } catch (e) {
    return (e as Error).message
  }
  return ''
}
const invalid = computed(() => drafts.value.some((d) => problem(d)))
async function save() {
  try {
    app.categories = await api.savePortCategories(drafts.value.map((d) => ({ name: d.name.trim().toLowerCase(), ports: d.ports })))
    reset()
    toast('Port categories saved.')
  } catch (e) {
    toast(message(e), 'error')
  }
}
</script>

<template>
  <div class="view">
    <header class="top panel">
      <h1>Settings</h1>
    </header>

    <section class="panel block">
      <h2>Appearance</h2>
      <div class="modes" role="radiogroup" aria-label="Transparency">
        <label v-for="m in modes" :key="m.value" class="mode" :class="{ on: settings.transparency === m.value }">
          <input v-model="settings.transparency" type="radio" name="transparency" :value="m.value" class="sr-only" />
          <span class="preview" :data-mode="m.value" aria-hidden="true"><i /><i /><i /></span>
          <b>{{ m.title }}</b>
          <span class="muted">{{ m.text }}</span>
        </label>
      </div>
      <div v-if="settings.transparency !== 'off'" class="sliders">
        <label class="slider">
          <span>Window background <span class="mono faint">{{ settings.backgroundOpacity }} %</span></span>
          <input v-model.number="settings.backgroundOpacity" type="range" min="0" max="90" step="5" />
        </label>
        <label v-if="settings.transparency === 'glass'" class="slider">
          <span>Panels <span class="mono faint">{{ settings.panelOpacity }} %</span></span>
          <input v-model.number="settings.panelOpacity" type="range" min="45" max="95" step="5" />
        </label>
        <p class="faint">{{ glassHint(info?.os ?? 'linux') }}</p>
      </div>
      <div class="colors">
        <label class="color"><input v-model="settings.textColor" type="color" /> Text</label>
        <label class="color"><input v-model="settings.mutedColor" type="color" /> Secondary text</label>
        <button class="btn ghost small" @click="resetColors">Default colours</button>
      </div>
      <label class="check" style="margin-top: 8px">
        <input v-model="settings.sidebarAutoHide" type="checkbox" />
        Hide the sidebar automatically (it appears when the mouse touches the left edge of the window)
      </label>
    </section>

    <section class="panel block">
      <h2>Automatic scan</h2>
      <p class="muted">Scans the current network while this window is open and tells you about new devices, expected devices that showed up and IP conflicts.</p>
      <div class="row">
        <label class="inline">Scan
          <select v-model.number="settings.autoScan" class="input" aria-label="Scan interval">
            <option v-for="i in intervals" :key="i.value" :value="i.value">{{ i.label }}</option>
          </select>
        </label>
        <label class="check"><input v-model="settings.notify" type="checkbox" /> Show a system notification</label>
      </div>
    </section>

    <section class="panel block">
      <h2>Export and import</h2>
      <p class="muted">Take your devices, own names, ignore list, expected devices, saved filters and port categories to another computer (Linux or Windows). Importing merges: nothing here is overwritten.</p>
      <div class="row">
        <label class="check"><input v-model="withHistory" type="checkbox" /> Include saved scans</label>
        <button class="btn" @click="doExport"><Icon name="download" />Export…</button>
        <button class="btn" @click="preview"><Icon name="upload" />Import…</button>
      </div>
      <div v-if="pending" class="import-preview">
        <p><b>{{ pending.path }}</b> would add {{ pending.report.networks_added }} networks, {{ pending.report.devices_added }} devices (and update {{ pending.report.devices_merged }}), {{ pending.report.expected_added }} expected devices, {{ pending.report.filters_added }} filters, {{ pending.report.categories_added }} port categories and {{ pending.report.snapshots_added }} saved scans.</p>
        <ul v-if="pending.report.skipped.length" class="muted">
          <li v-for="s in pending.report.skipped" :key="s">kept here: {{ s }}</li>
        </ul>
        <div class="row">
          <button class="btn primary" @click="doImport">Import</button>
          <button class="btn ghost" @click="pending = null">Cancel</button>
        </div>
      </div>
    </section>

    <section class="panel block">
      <h2>Port categories</h2>
      <p class="muted">Used by “Scan ports” in the right-click menu. Your own categories are shared with <span class="mono">netscan ports</span>; one with the name of a built-in category replaces it.</p>
      <div class="table-box">
        <table class="t">
          <thead>
            <tr><th scope="col" style="width: 24%">Category</th><th scope="col" style="width: 76%">Ports</th></tr>
          </thead>
          <tbody>
            <tr v-for="c in builtin" :key="c.name">
              <td>{{ c.name }}</td>
              <td class="mono muted">{{ formatPorts(c.ports) }}</td>
            </tr>
          </tbody>
        </table>
      </div>
      <h3>Own categories</h3>
      <div v-for="(d, i) in drafts" :key="i" class="own">
        <input v-model="d.name" class="input" placeholder="cameras" aria-label="Category name" maxlength="32" />
        <input v-model="d.ports" class="input mono" :class="{ invalid: d.ports && problem(d) }" placeholder="554, 8000-8010" aria-label="Ports" />
        <button class="btn icon" :aria-label="`Remove ${d.name || 'category'}`" @click="drafts.splice(i, 1)"><Icon name="close" /></button>
        <span v-if="(d.name || d.ports) && problem(d)" class="err">{{ problem(d) }}</span>
      </div>
      <div class="row">
        <button class="btn" @click="drafts.push({ name: '', ports: '' })">Add category</button>
        <button class="btn primary" :disabled="invalid" @click="save">Save</button>
        <button class="btn ghost" @click="reset">Undo changes</button>
      </div>
    </section>

    <section v-if="info" class="panel block">
      <h2>About</h2>
      <dl>
        <dt>Version</dt>
        <dd>{{ info.version }}</dd>
        <dt>Scanner</dt>
        <dd v-if="info.os === 'linux'" class="mono">{{ info.probePath }} <span :class="info.probeFound ? 'muted' : 'err'">{{ info.probeFound ? '(installed)' : '(missing – run: cargo xtask install)' }}</span></dd>
        <dd v-else>built in (asks every address with SendARP, no administrator rights needed)</dd>
        <dt>Settings file</dt>
        <dd class="mono">{{ info.configPath ?? '–' }}</dd>
        <dt>Port categories</dt>
        <dd class="mono">{{ info.portsPath ?? '–' }}</dd>
        <dt>Data</dt>
        <dd class="mono">{{ info.stateDir ?? '–' }}</dd>
        <dt>History</dt>
        <dd>keeps {{ info.historyKeep }} scans per network <span class="faint">([history] keep in the settings file)</span></dd>
      </dl>
    </section>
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
  padding: 14px 18px;
}
h1 {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
}
.block {
  padding: 16px 18px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
h2 {
  margin: 0;
  font-size: 15px;
}
h3 {
  margin: 8px 0 0;
  font-size: 13px;
}
p {
  margin: 0;
}
.modes {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
  gap: var(--gap);
}
.mode {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 12px;
  border: 1px solid var(--line);
  cursor: pointer;
}
.mode.on {
  border-color: var(--accent-text);
  background: var(--select);
}
.mode:focus-within {
  outline: 2px solid var(--accent-text);
}
/* Kleine Vorschau: Streifen = Hintergrund des Desktops, Kästen = Panels. */
.preview {
  display: flex;
  gap: 4px;
  height: 46px;
  padding: 6px;
  margin-bottom: 6px;
  background: repeating-linear-gradient(135deg, #2e3b6b 0 8px, #4a3f78 8px 16px, #1d6b72 16px 24px);
}
.preview[data-mode='off'] {
  background: #0f1115;
}
.preview i {
  flex: 1;
  background: #15181e;
  border: 1px solid #2a2f3a;
}
.preview i:first-child {
  flex: 0 0 18%;
}
.preview[data-mode='glass'] i {
  background: linear-gradient(160deg, rgba(255, 255, 255, 0.12), rgba(255, 255, 255, 0.03)), rgba(21, 24, 30, 0.55);
  border-color: rgba(255, 255, 255, 0.2);
}
.preview[data-mode='clear'] i {
  background: transparent;
  border-color: rgba(255, 255, 255, 0.35);
}
.colors {
  display: flex;
  align-items: center;
  gap: 16px;
  margin-top: 10px;
}
.color {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}
.color input {
  width: 32px;
  height: 22px;
  padding: 0;
  border: 1px solid var(--line);
  background: none;
}
.sliders {
  display: flex;
  flex-direction: column;
  gap: 10px;
  max-width: 520px;
}
.slider {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.own {
  display: grid;
  grid-template-columns: 180px minmax(0, 1fr) 36px;
  gap: 8px;
  align-items: center;
}
.own .err {
  grid-column: 1 / -1;
}
.err {
  color: #f0a27a;
}
.row {
  display: flex;
  gap: 8px;
}
dl {
  display: grid;
  grid-template-columns: 140px minmax(0, 1fr);
  gap: 8px 12px;
  margin: 0;
}
dt {
  color: var(--muted);
}
dd {
  margin: 0;
  overflow-wrap: anywhere;
}
.inline {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}
.import-preview {
  border-left: 3px solid var(--accent);
  padding: 4px 12px;
  margin-top: 10px;
}
.import-preview ul {
  margin: 6px 0;
  padding-left: 18px;
}
</style>
