<script setup lang="ts">
// „Scan“ mit Optionen: Bereich, nur neue Geräte, Ignorierte, Namen, Verlauf.
import { computed, ref } from 'vue'
import Icon from './Icon.vue'
import { isIpv4 } from '../logic'
import { api } from '../api'
import { app, runScan, settings } from '../state'
import { useOutside } from '../outside'

const open = ref(false)
const root = ref<HTMLElement>()
useOutside(root, () => (open.value = false))

const o = settings.scan
const useRange = ref(!!(o.rangeFrom || o.rangeTo))
const net = computed(() => app.overview?.current?.net ?? '')
const rangeOk = computed(() => !useRange.value || (isIpv4(o.rangeFrom) && isIpv4(o.rangeTo)))
const partial = computed(() => useRange.value || o.skipKnown)

function setRange(on: boolean) {
  useRange.value = on
  if (!on) Object.assign(o, { rangeFrom: '', rangeTo: '' })
  else if (!o.rangeFrom && net.value) {
    const base = net.value.split('/')[0].split('.').slice(0, 3).join('.')
    Object.assign(o, { rangeFrom: `${base}.1`, rangeTo: `${base}.254` })
  }
}
const active = computed(() => [useRange.value, o.skipKnown, o.includeIgnored, o.skipNames, o.noHistory].filter(Boolean).length)

async function start() {
  open.value = false
  await runScan(useRange.value ? {} : { rangeFrom: '', rangeTo: '' })
}
</script>

<template>
  <div ref="root" class="split">
    <button v-if="!app.scan.running" class="btn primary" :disabled="!rangeOk" @click="start">
      <Icon name="scan" />Scan<span v-if="active" class="count">{{ active }}</span>
    </button>
    <button v-else class="btn" @click="api.cancelScan()"><Icon name="stop" />Stop</button>
    <button class="btn primary icon" :aria-expanded="open" aria-label="Scan options" :disabled="app.scan.running" @click="open = !open">
      <Icon name="chevron" />
    </button>
    <div v-if="open" class="popover" role="dialog" aria-label="Scan options" style="width: 370px">
      <div class="title">What to scan</div>
      <label class="check"><input type="radio" name="range" :checked="!useRange" @change="setRange(false)" />Whole network <span class="mono faint">{{ net }}</span></label>
      <label class="check"><input type="radio" name="range" :checked="useRange" @change="setRange(true)" />Only a range</label>
      <div v-if="useRange" class="range">
        <input v-model="o.rangeFrom" class="input mono" :class="{ invalid: !isIpv4(o.rangeFrom) }" aria-label="First address" />
        <span class="faint">–</span>
        <input v-model="o.rangeTo" class="input mono" :class="{ invalid: !isIpv4(o.rangeTo) }" aria-label="Last address" />
      </div>
      <label class="check"><input v-model="o.skipKnown" type="checkbox" />Only look for new devices <span class="faint">(skip known)</span></label>
      <label class="check"><input v-model="o.includeIgnored" type="checkbox" />Include ignored devices</label>
      <div class="title">Details</div>
      <label class="check"><input type="checkbox" :checked="!o.skipNames" @change="o.skipNames = !($event.target as HTMLInputElement).checked" />Look up names <span class="faint">(DNS, mDNS, NetBIOS)</span></label>
      <label class="check"><input type="checkbox" :checked="!o.noHistory && !partial" :disabled="partial" @change="o.noHistory = !($event.target as HTMLInputElement).checked" />Save in history</label>
      <p v-if="partial" class="faint note">A partial scan only adds devices: it marks none as offline and is not saved in the history.</p>
      <button class="btn primary" style="margin-top: 6px" :disabled="!rangeOk" @click="start"><Icon name="scan" />Scan now</button>
    </div>
  </div>
</template>

<style scoped>
.split {
  position: relative;
  display: inline-flex;
}
.split > .btn.icon {
  border-left: 1px solid rgba(255, 255, 255, 0.25);
  width: 32px;
}
.count {
  font-size: 11px;
  padding: 0 5px;
  background: rgba(255, 255, 255, 0.2);
}
.range {
  display: flex;
  align-items: center;
  gap: 6px;
  padding-left: 26px;
}
.range .input {
  flex: 1;
  width: 0;
}
.note {
  margin: 2px 0 0;
  font-size: 12px;
}
</style>
