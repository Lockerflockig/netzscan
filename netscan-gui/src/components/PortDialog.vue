<script setup lang="ts">
// Ports gezielt wählen: Kategorien ankreuzen und/oder eigene Ports eingeben.
import { computed, nextTick, ref, watch } from 'vue'
import { formatPorts, label, parsePorts } from '../logic'
import { app, scanPorts } from '../state'

const device = computed(() => app.devices.find((d) => d.key === app.portDialog) ?? null)
const picked = ref<string[]>([])
const custom = ref('')
const box = ref<HTMLElement>()

const error = computed(() => {
  if (!custom.value.trim()) return ''
  try {
    parsePorts(custom.value)
    return ''
  } catch (e) {
    return (e as Error).message
  }
})
const total = computed(() => {
  const s = new Set<number>()
  for (const c of app.categories) if (picked.value.includes(c.name)) c.ports.forEach((p) => s.add(p))
  if (custom.value.trim() && !error.value) parsePorts(custom.value).forEach((p) => s.add(p))
  return s.size
})

watch(device, async (d) => {
  if (!d) return
  picked.value = []
  custom.value = ''
  await nextTick()
  box.value?.querySelector<HTMLElement>('input')?.focus()
})

function close() {
  app.portDialog = ''
}
function start() {
  const d = device.value
  if (!d || !total.value || error.value) return
  close()
  scanPorts(d, picked.value, custom.value)
}
</script>

<template>
  <div v-if="device" class="backdrop" @mousedown.self="close" @keydown.esc="close">
    <div ref="box" class="dialog panel" role="dialog" aria-modal="true" aria-labelledby="pd-title">
      <h2 id="pd-title">Scan ports of {{ label(device) || device.ip }} <span class="mono muted">{{ device.ip }}</span></h2>
      <p class="muted">Only devices on your own network can be checked. Results are kept with the device.</p>
      <div class="cats">
        <label v-for="c in app.categories" :key="c.name" class="check">
          <input v-model="picked" type="checkbox" :value="c.name" />
          <span class="name">{{ c.name }}<span v-if="c.custom" class="faint"> (own)</span></span>
          <span class="mono faint ports">{{ formatPorts(c.ports) }}</span>
        </label>
      </div>
      <label class="field">
        <span class="muted">Single ports and ranges</span>
        <input v-model="custom" class="input mono" :class="{ invalid: error }" placeholder="22, 8000-8100" @keydown.enter="start" />
        <span v-if="error" class="err">{{ error }}</span>
      </label>
      <div class="actions">
        <span class="faint">{{ total }} ports</span>
        <button class="btn" @click="close">Cancel</button>
        <button class="btn primary" :disabled="!total || !!error" @click="start">Scan ports</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.backdrop {
  position: fixed;
  inset: 0;
  z-index: 40;
  background: rgba(0, 0, 0, 0.45);
  display: grid;
  place-items: center;
  padding: 20px;
}
.dialog {
  width: min(560px, 100%);
  max-height: 100%;
  overflow: auto;
  padding: 20px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  background: rgba(var(--panel-rgb), 0.98);
}
h2 {
  margin: 0;
  font-size: 16px;
}
p {
  margin: 0;
}
.cats {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0 16px;
}
.name {
  min-width: 84px;
}
.ports {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11.5px;
}
.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.err {
  color: #f0a27a;
  font-size: 12px;
}
.actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}
.actions .faint {
  margin-right: auto;
}
</style>
