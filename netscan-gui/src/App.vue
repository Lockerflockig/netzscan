<script setup lang="ts">
import { onBeforeUnmount, onMounted } from 'vue'
import Sidebar from './components/Sidebar.vue'
import ContextMenu from './components/ContextMenu.vue'
import PortDialog from './components/PortDialog.vue'
import Toasts from './components/Toasts.vue'
import DevicesView from './views/DevicesView.vue'
import NetworksView from './views/NetworksView.vue'
import HistoryView from './views/HistoryView.vue'
import CompareView from './views/CompareView.vue'
import SettingsView from './views/SettingsView.vue'
import { app, applyAppearance, loadCategories, loadDevices, loadOverview, runScan } from './state'

function typing(t: EventTarget | null) {
  return t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement
}

function onKey(e: KeyboardEvent) {
  // F5 / Strg+R: scannen statt die Seite neu zu laden.
  if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'r')) {
    e.preventDefault()
    runScan()
  } else if (e.key === '/' && !typing(e.target)) {
    e.preventDefault()
    app.view = 'devices'
    setTimeout(() => document.querySelector<HTMLInputElement>('.search input')?.focus())
  }
}
// Kein Browser-Kontextmenü („Neu laden“ …) außer in Eingabefeldern.
function onContext(e: MouseEvent) {
  if (!typing(e.target)) e.preventDefault()
}

onMounted(async () => {
  applyAppearance()
  window.addEventListener('keydown', onKey)
  window.addEventListener('contextmenu', onContext)
  await loadOverview()
  await Promise.all([loadDevices(), loadCategories()])
})
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKey)
  window.removeEventListener('contextmenu', onContext)
})
</script>

<template>
  <div class="shell">
    <Sidebar />
    <main class="content">
      <DevicesView v-if="app.view === 'devices'" />
      <NetworksView v-else-if="app.view === 'networks'" />
      <HistoryView v-else-if="app.view === 'history'" />
      <CompareView v-else-if="app.view === 'compare'" />
      <SettingsView v-else />
    </main>
    <ContextMenu />
    <PortDialog />
    <Toasts />
  </div>
</template>

<style scoped>
.shell {
  display: flex;
  gap: var(--gap);
  height: 100%;
  padding: var(--gap);
}
.content {
  flex: 1;
  min-width: 0;
  height: 100%;
}
</style>
