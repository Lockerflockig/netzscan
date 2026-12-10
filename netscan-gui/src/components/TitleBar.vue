<script setup lang="ts">
// Eigene Titelleiste statt der des Systems: sie ist so durchsichtig wie der Fensterhintergrund.
// Ziehen verschiebt das Fenster, Doppelklick maximiert (data-tauri-drag-region).
import Icon from './Icon.vue'
import { api } from '../api'
</script>

<template>
  <header class="titlebar" data-tauri-drag-region>
    <Icon name="logo" :size="14" class="logo" data-tauri-drag-region />
    <span class="title" data-tauri-drag-region>netscan</span>
    <div class="controls">
      <button class="ctl" title="Minimize" aria-label="Minimize" @click="api.windowAction('minimize')"><Icon name="minimize" :size="14" /></button>
      <button class="ctl" title="Maximize" aria-label="Maximize" @click="api.windowAction('maximize')"><Icon name="maximize" :size="12" /></button>
      <button class="ctl close" title="Close" aria-label="Close" @click="api.windowAction('close')"><Icon name="close" :size="14" /></button>
    </div>
  </header>
</template>

<style scoped>
.titlebar {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 32px;
  flex: none;
  padding-left: 12px;
  user-select: none;
  -webkit-user-select: none;
}
.logo {
  color: var(--accent-text);
}
.title {
  flex: 1;
  color: var(--muted);
  font-size: 12px;
}
.controls {
  display: flex;
  height: 100%;
}
.ctl {
  width: 46px;
  height: 100%;
  display: grid;
  place-items: center;
  border: 0;
  background: transparent;
  color: var(--text-2);
  cursor: default;
}
.ctl:hover {
  background: rgba(255, 255, 255, 0.08);
  color: var(--text);
}
.ctl.close:hover {
  background: #c42b1c;
  color: #fff;
}
</style>
