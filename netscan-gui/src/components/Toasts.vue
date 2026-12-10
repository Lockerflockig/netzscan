<script setup lang="ts">
import { app, dismiss } from '../state'
</script>

<template>
  <div class="toasts" role="status" aria-live="polite">
    <div v-for="t in app.toasts" :key="t.id" class="toast" :class="t.kind">
      <span>{{ t.text }}</span>
      <button class="btn ghost small" aria-label="Dismiss" @click="dismiss(t.id)">×</button>
    </div>
  </div>
</template>

<style scoped>
.toasts {
  position: fixed;
  right: 16px;
  bottom: 16px;
  z-index: 60;
  display: flex;
  flex-direction: column;
  gap: 8px;
  max-width: 420px;
}
.toast {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 8px 8px 14px;
  background: rgba(28, 32, 41, 0.97);
  border: 1px solid var(--line);
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.4);
}
.toast span {
  flex: 1;
}
.toast.error {
  border-color: var(--gone);
}
</style>
