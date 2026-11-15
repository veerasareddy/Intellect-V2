// Intellect V2 UI. Runs entirely on the in-browser V2 mock engine (src/engine): every /api and /ws
// request is answered by src/mock (see src/mock/install.ts) and anything else is blocked, so the
// UI can never reach a broker, the network or the V1 installation.
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import { fileURLToPath } from 'node:url'
export default defineConfig({
  plugins: [react()],
  resolve: { alias: { '@engine': fileURLToPath(new URL('./src/engine', import.meta.url)) } },
  server: { host: '127.0.0.1', port: 5373, strictPort: true },
  build: { outDir: 'dist', sourcemap: false, cssMinify: false },
  test: { include: ['src/**/*.test.{ts,tsx}'] },
})
