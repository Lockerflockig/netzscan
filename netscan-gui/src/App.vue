<script setup lang="ts">
import { onBeforeUnmount, onMounted, watch } from "vue";
import Sidebar from "./components/Sidebar.vue";
import TitleBar from "./components/TitleBar.vue";
import ContextMenu from "./components/ContextMenu.vue";
import PortDialog from "./components/PortDialog.vue";
import Toasts from "./components/Toasts.vue";
import DevicesView from "./views/DevicesView.vue";
import ExpectView from "./views/ExpectView.vue";
import NetworksView from "./views/NetworksView.vue";
import HistoryView from "./views/HistoryView.vue";
import CompareView from "./views/CompareView.vue";
import SettingsView from "./views/SettingsView.vue";
import {
  app,
  applyAppearance,
  autoScanOnce,
  loadCategories,
  loadDevices,
  loadExpected,
  loadOverview,
  runScan,
  settings,
} from "./state";

// Automatischer Scan, solange das Fenster offen ist (Einstellungen → Automatic scan).
let auto: number | undefined;
watch(
  () => settings.autoScan,
  (s) => {
    window.clearInterval(auto);
    if (s >= 30) auto = window.setInterval(autoScanOnce, s * 1000);
  },
  { immediate: true },
);

function typing(t: EventTarget | null) {
  return (
    t instanceof HTMLInputElement ||
    t instanceof HTMLTextAreaElement ||
    t instanceof HTMLSelectElement
  );
}

function onKey(e: KeyboardEvent) {
  // F5 / Strg+R: scannen statt die Seite neu zu laden.
  if (
    e.key === "F5" ||
    ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "r")
  ) {
    e.preventDefault();
    runScan();
  } else if (e.key === "/" && !typing(e.target)) {
    e.preventDefault();
    app.view = "devices";
    setTimeout(() =>
      document.querySelector<HTMLInputElement>(".search input")?.focus(),
    );
  }
}
// Kein Browser-Kontextmenü („Neu laden“ …) außer in Eingabefeldern.
function onContext(e: MouseEvent) {
  if (!typing(e.target)) e.preventDefault();
}

onMounted(async () => {
  applyAppearance();
  window.addEventListener("keydown", onKey);
  window.addEventListener("contextmenu", onContext);
  await loadOverview();
  await Promise.all([loadDevices(), loadCategories(), loadExpected()]);
});
onBeforeUnmount(() => {
  window.clearInterval(auto);
  window.removeEventListener("keydown", onKey);
  window.removeEventListener("contextmenu", onContext);
});
</script>

<template>
  <div class="window">
    <TitleBar />
    <div class="shell">
      <Sidebar />
      <main class="content">
        <DevicesView v-if="app.view === 'devices'" />
        <ExpectView v-else-if="app.view === 'expected'" />
        <NetworksView v-else-if="app.view === 'networks'" />
        <HistoryView v-else-if="app.view === 'history'" />
        <CompareView v-else-if="app.view === 'compare'" />
        <SettingsView v-else />
      </main>
      <ContextMenu />
      <PortDialog />
      <Toasts />
    </div>
  </div>
</template>

<style scoped>
.window {
  display: flex;
  flex-direction: column;
  height: 100%;
}
.shell {
  display: flex;
  gap: var(--gap);
  flex: 1;
  min-height: 0;
  padding: 0 var(--gap) var(--gap);
}
.content {
  flex: 1;
  min-width: 0;
  height: 100%;
}
</style>
