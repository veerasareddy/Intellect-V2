/// <reference types="vitest/config" />
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

// Port 5273 with strictPort: V1 owns 5173 and must never be displaced (23-isolation).
export default defineConfig({
  plugins: [react()],
  server: { port: 5273, strictPort: true, host: '127.0.0.1' },
  preview: { port: 5274, strictPort: true, host: '127.0.0.1' },
  worker: { format: 'es' },
  test: {
    environment: 'jsdom',
    globals: true,
    setupFiles: ['./tests/unit/setup.ts'],
    include: ['tests/unit/**/*.test.{ts,tsx}'],
  },
})
