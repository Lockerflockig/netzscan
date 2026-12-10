import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

// Tauri erwartet den Entwicklungsserver fest auf Port 5173 (siehe src-tauri/tauri.conf.json).
export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { target: 'es2022', sourcemap: false },
})
