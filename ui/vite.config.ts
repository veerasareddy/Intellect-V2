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
  build: { outDir: 'dist', sourcemap: false },
  test: { include: ['src/**/*.test.{ts,tsx}'], environment: 'node' },
})
