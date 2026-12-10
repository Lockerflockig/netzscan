<script setup lang="ts">
// Ausblende-Filter: Geräte nach Art (offline, ignoriert …) oder Hersteller verstecken.
import { computed, ref } from 'vue'
import Icon from './Icon.vue'
import { DEFAULT_HIDE, hiddenCriteria, vendorLabel } from '../logic'
import { settings } from '../state'
import { useOutside } from '../outside'
import type { DeviceRow } from '../types'

const props = defineProps<{ devices: DeviceRow[] }>()
const open = ref(false)
const root = ref<HTMLElement>()
useOutside(root, () => (open.value = false))

const h = settings.hide
const kinds = computed(() => [
  { key: 'offline' as const, label: 'Offline devices', n: props.devices.filter((d) => !d.online).length },
  { key: 'ignored' as const, label: 'Ignored devices', n: props.devices.filter((d) => d.ignored).length },
  { key: 'randomMac' as const, label: 'Random MAC addresses', n: props.devices.filter((d) => d.randomMac).length },
  { key: 'own' as const, label: 'This computer', n: props.devices.filter((d) => d.own).length },
  { key: 'gateway' as const, label: 'Router (gateway)', n: props.devices.filter((d) => d.gateway).length },
])
const vendors = computed(() => {
  const m = new Map<string, number>()
  for (const d of props.devices) m.set(vendorLabel(d), (m.get(vendorLabel(d)) ?? 0) + 1)
  for (const v of h.vendors) if (!m.has(v)) m.set(v, 0)
  return [...m.entries()].sort((a, b) => a[0].localeCompare(b[0]))
})
function toggleVendor(v: string, hide: boolean) {
  const i = h.vendors.indexOf(v)
  if (hide && i < 0) h.vendors.push(v)
  if (!hide && i >= 0) h.vendors.splice(i, 1)
}
function showAll() {
  Object.assign(h, { offline: false, ignored: false, randomMac: false, own: false, gateway: false, vendors: [] })
}
function defaults() {
  Object.assign(h, structuredClone(DEFAULT_HIDE))
}
</script>

<template>
  <div ref="root" style="position: relative">
    <button class="btn" :aria-expanded="open" aria-haspopup="dialog" @click="open = !open">
      <Icon name="filter" />Hide<span v-if="hiddenCriteria(h)" class="chip">{{ hiddenCriteria(h) }}</span>
      <Icon name="chevron" :size="14" />
    </button>
    <div v-if="open" class="popover" role="dialog" aria-label="Hide devices" style="width: 290px">
      <div class="title">Hide devices</div>
      <label v-for="k in kinds" :key="k.key" class="check">
        <input v-model="h[k.key]" type="checkbox" />
        <span style="flex: 1">{{ k.label }}</span>
        <span class="faint">{{ k.n }}</span>
      </label>
      <div class="title">Vendors</div>
      <div class="vendors">
        <label v-for="[v, n] in vendors" :key="v" class="check">
          <input type="checkbox" :checked="h.vendors.includes(v)" @change="toggleVendor(v, ($event.target as HTMLInputElement).checked)" />
          <span style="flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{{ v }}</span>
          <span class="faint">{{ n }}</span>
        </label>
      </div>
      <div style="display: flex; gap: 8px; margin-top: 6px">
        <button class="btn small" @click="showAll">Show everything</button>
        <button class="btn small ghost" @click="defaults">Defaults</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.vendors {
  max-height: 210px;
  overflow: auto;
  margin-right: -8px;
  padding-right: 8px;
}
</style>
