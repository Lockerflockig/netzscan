<script setup lang="ts">
// Schlichte Strich-Symbole, alle 24×24.
defineProps<{ name: string; size?: number }>()
const paths: Record<string, string> = {
  logo: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zm0 4.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9zM12 12l6-6',
  devices: 'M3 4h18v12H3zM8 20h8',
  networks: 'M5 12a10 10 0 0 1 14 0M8.5 15.5a5 5 0 0 1 7 0M12 19h.01',
  history: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7v5l3 2',
  compare: 'M4 8h13l-3-3M20 16H7l3 3',
  settings: 'M4 7h10M18 7h2M4 17h4M12 17h8M16 5v4M10 15v4',
  scan: 'M20 12a8 8 0 1 1-2.3-5.7M20 4v4h-4',
  search: 'M11 5a6 6 0 1 0 0 12 6 6 0 0 0 0-12zM20 20l-4.5-4.5',
  chevron: 'm7 10 5 5 5-5',
  right: 'm10 7 5 5-5 5',
  close: 'M6 6l12 12M18 6 6 18',
  eye: 'M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z',
  eyeOff: 'M3 3l18 18M10.6 5.1A10 10 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-3.2 4M6.6 6.6C3.7 8.5 2 12 2 12s3.5 7 10 7a9.6 9.6 0 0 0 4.4-1',
  power: 'M12 3v8M6.3 6.3a8 8 0 1 0 11.4 0',
  ports: 'M4 6h16v12H4zM8 10v4M12 10v4M16 10v4',
  copy: 'M8 8h12v12H8zM4 16V4h12',
  pencil: 'M4 20h4L19 9l-4-4L4 16zM14 6l4 4',
  filter: 'M4 5h16l-6 8v6l-4-2v-4z',
  swap: 'M7 4 3 8l4 4M3 8h14M17 12l4 4-4 4M21 16H7',
  stop: 'M7 7h10v10H7z',
  pin: 'M12 17v4M8 3h8l-1 6 3 3H6l3-3z',
  expect: 'M10 6h10M10 12h10M10 18h10M3.5 6l1.5 1.5L7.5 5M3.5 12l1.5 1.5L7.5 11M4 18h3',
  test: 'M9 3h6M10 3v6l-5 9a2 2 0 0 0 1.7 3h10.6a2 2 0 0 0 1.7-3l-5-9V3',
  grid: 'M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z',
  download: 'M12 4v11M7 10l5 5 5-5M4 20h16',
  upload: 'M12 20V9M7 14l5-5 5 5M4 4h16',
  minimize: 'M6 12h12',
  maximize: 'M6 6h12v12H6z',
}
</script>

<template>
  <svg
    :width="size ?? 16"
    :height="size ?? 16"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <path :d="paths[name]" />
  </svg>
</template>
