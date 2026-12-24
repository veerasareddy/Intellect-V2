// Intellect V2 UI. Every /api and /ws call is answered by the in-browser mock engine
// (src/mock/install.ts); anything else is blocked, so the UI can never reach a broker or the network.
import { fileURLToPath } from 'node:url'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'

const src = (p: string) => fileURLToPath(new URL(p, import.meta.url))

export default defineConfig({
  plugins: [react()],
  resolve: { alias: { '@engine': src('./src/engine'), '@': src('./src') } },
  server: { host: '127.0.0.1', port: 5373, strictPort: true },
  // No file is inlined as `data:`; the content policy of the desktop shell refuses it (21 §4).
  build: { outDir: 'dist', sourcemap: false, assetsInlineLimit: 0 },
  test: { include: ['src/**/*.test.{ts,tsx}'], environment: 'node' },
})
