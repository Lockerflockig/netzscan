<script setup lang="ts">
// Seitenleiste: eingeklappt ganz unsichtbar; sie erscheint, sobald die Maus an den linken
// Fensterrand kommt (oder per Tastatur hineingesprungen wird), und verschwindet nach dem Verlassen.
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import Icon from './Icon.vue'
import { app, currentNetwork, selectNetwork, settings, type View } from '../state'
import { ago } from '../logic'

const open = ref(false)
const WIDE = 232
const EDGE = 10 // so nah am linken Fensterrand erscheint sie (Pixel)
let closeTimer: number | undefined

const collapsed = computed(() => settings.sidebarAutoHide && !open.value)

function onMove(e: MouseEvent) {
  if (!settings.sidebarAutoHide) return
  if (e.clientX <= EDGE) {
    clearTimeout(closeTimer)
    open.value = true
  } else if (open.value && e.clientX > WIDE + 24) {
    clearTimeout(closeTimer)
    closeTimer = window.setTimeout(() => (open.value = false), 350)
  }
}
onMounted(() => window.addEventListener('mousemove', onMove))
onBeforeUnmount(() => window.removeEventListener('mousemove', onMove))

const items: { view: View; label: string; icon: string }[] = [
  { view: 'devices', label: 'Devices', icon: 'devices' },
  { view: 'expected', label: 'Expected', icon: 'expect' },
  { view: 'networks', label: 'Networks', icon: 'networks' },
  { view: 'history', label: 'History', icon: 'history' },
  { view: 'compare', label: 'Compare', icon: 'compare' },
  { view: 'settings', label: 'Settings', icon: 'settings' },
]

function count(v: View) {
  if (v === 'devices') return currentNetwork()?.devices ?? ''
  if (v === 'networks') return app.overview?.networks.length ?? ''
  return ''
}

function onFocusOut(e: FocusEvent) {
  const nav = e.currentTarget as HTMLElement
  if (!nav.contains(e.relatedTarget as Node | null)) open.value = false
}

const showNets = ref(false)
async function pick(id: string) {
  showNets.value = false
  await selectNetwork(id)
}
</script>

<template>
  <div class="slot" :style="{ width: settings.sidebarAutoHide ? '0px' : WIDE + 'px' }">
    <nav
      class="sidebar panel"
      :class="{ collapsed, overlay: settings.sidebarAutoHide && open }"
      aria-label="Main"
      @focusin="open = true"
      @focusout="onFocusOut"
      @mouseenter="open = true"
    >
      <div class="brand">
        <Icon name="logo" :size="22" style="color: var(--accent-text)" />
        <span class="wide-only">netscan</span>
        <span v-if="app.demo" class="chip wide-only" title="Running in a browser without Tauri">demo data</span>
      </div>

      <div class="net-switch">
        <button class="btn net" :aria-expanded="showNets" :title="currentNetwork()?.label" @click="showNets = !showNets">
          <Icon name="networks" />
          <span class="wide-only net-text">
            <span>{{ currentNetwork()?.label ?? 'No network' }}</span>
            <span class="mono muted">{{ currentNetwork()?.net }}</span>
          </span>
          <Icon class="wide-only" name="chevron" />
        </button>
        <div v-if="showNets && !collapsed" class="net-list" role="listbox" aria-label="Network">
          <button
            v-for="n in app.overview?.networks ?? []"
            :key="n.id"
            role="option"
            :aria-selected="n.id === app.networkId"
            @click="pick(n.id)"
          >
            <span>{{ n.label }}<span v-if="n.current" class="chip" style="margin-left: 6px">connected</span></span>
            <span class="mono faint">{{ n.net }}</span>
          </button>
        </div>
      </div>

      <div class="items">
        <button
          v-for="it in items"
          :key="it.view"
          class="item"
          :aria-current="app.view === it.view ? 'page' : undefined"
          :title="collapsed ? it.label : undefined"
          @click="app.view = it.view"
        >
          <Icon :name="it.icon" :size="17" />
          <span class="wide-only label">{{ it.label }}</span>
          <span class="wide-only faint">{{ count(it.view) }}</span>
        </button>
      </div>

      <div class="foot wide-only">
        <template v-if="currentNetwork()">
          <span class="faint">Last scan</span>
          <span>{{ ago(currentNetwork()!.lastScan) || 'never' }}</span>
          <span v-if="currentNetwork()!.gatewayMac" class="faint mono" style="font-size: 11.5px">gw {{ currentNetwork()!.gatewayMac }}</span>
        </template>
        <button class="btn ghost small pin" :title="settings.sidebarAutoHide ? 'Keep sidebar open' : 'Fold sidebar automatically'" @click="settings.sidebarAutoHide = !settings.sidebarAutoHide">
          <Icon name="pin" :size="14" />{{ settings.sidebarAutoHide ? 'Pin open' : 'Auto-hide' }}
        </button>
      </div>
    </nav>
  </div>
</template>

<style scoped>
.slot {
  position: relative;
  flex: none;
  height: 100%;
  transition: width 0.15s;
}
.sidebar {
  position: absolute;
  inset: 0 auto 0 0;
  width: 232px;
  z-index: 20;
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 14px 10px;
  background: var(--rail);
  overflow: hidden;
  transition:
    opacity 0.15s ease,
    transform 0.15s ease;
}
/* Eingeklappt: unsichtbar und nicht anklickbar, bleibt aber per Tab erreichbar (öffnet dann). */
.sidebar.collapsed {
  opacity: 0;
  transform: translateX(-24px);
  pointer-events: none;
}
.sidebar.overlay {
  box-shadow: 12px 0 32px rgba(0, 0, 0, 0.4);
  /* liegt über dem Inhalt: den darunter weichzeichnen, damit sie auch durchsichtig lesbar bleibt */
  background: rgba(12, 14, 18, max(var(--panel-alpha), 0.88));
  backdrop-filter: blur(16px);
  -webkit-backdrop-filter: blur(16px);
}
.brand {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 28px;
  padding: 0 7px;
  font-weight: 600;
  font-size: 15px;
}
.net-switch {
  position: relative;
}
.btn.net {
  width: 100%;
  justify-content: flex-start;
  min-height: 46px;
  padding: 0 11px;
  text-align: left;
}
.net-text {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
  line-height: 1.3;
}
.net-text span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.net-list {
  position: absolute;
  top: 50px;
  left: 0;
  right: 0;
  z-index: 5;
  display: flex;
  flex-direction: column;
  background: rgba(var(--panel-rgb), 0.97);
  border: 1px solid var(--line);
}
.net-list button {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 1px;
  padding: 8px 11px;
  border: 0;
  background: transparent;
  cursor: pointer;
  text-align: left;
}
.net-list button:hover,
.net-list button[aria-selected='true'] {
  background: #262b35;
}
.items {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.item {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 38px;
  padding: 0 10px;
  border: 0;
  background: transparent;
  color: var(--text-2);
  cursor: pointer;
  text-align: left;
  white-space: nowrap;
}
.item .label {
  flex: 1;
}
.item:hover {
  color: var(--text);
  background: rgba(255, 255, 255, 0.04);
}
.item[aria-current='page'] {
  background: #1c2029;
  color: var(--text);
}
.foot {
  margin-top: auto;
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 10px;
  background: var(--panel);
  border: 1px solid var(--line-soft);
}
.pin {
  margin-top: 6px;
  justify-content: flex-start;
  padding: 0 6px;
}
</style>
