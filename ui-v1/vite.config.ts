// V1 UI on the V2 mock engine. There is deliberately NO proxy: nothing in this app can reach the
// V1 backend on :8000. Every /api and /ws request is answered in the browser by src/mock (see
// src/mock/install.ts); anything else is blocked and listed in window.__intellectBlocked.
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import { fileURLToPath } from 'node:url'

export default defineConfig({
  plugins: [react()],
  resolve: { alias: { '@v2': fileURLToPath(new URL('../ui/src', import.meta.url)) } },
  server: { host: '127.0.0.1', port: 5373, strictPort: true, fs: { allow: ['..'] } },
  build: { outDir: 'dist', sourcemap: false, cssMinify: false, css: { transformer: 'postcss' } },
})
