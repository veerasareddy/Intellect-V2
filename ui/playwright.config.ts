import { defineConfig, devices } from '@playwright/test'

// CI tests the built pages, several at once: much faster than one worker against the development server. Locally the
// development server is used (or the one already running), one test at a time.
const ci = Boolean(process.env.CI)

export default defineConfig({
  testDir: './tests',
  workers: ci ? 2 : 1,
  expect: { timeout: 10_000 },
  reporter: [['list']],
  use: { baseURL: 'http://127.0.0.1:5373' },
  webServer: { command: ci ? 'npx vite build && npx vite preview --host 127.0.0.1 --port 5373 --strictPort' : 'npx vite', url: 'http://127.0.0.1:5373/', reuseExistingServer: !ci, timeout: 60_000 },
  projects: [{ name: 'desktop', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } } }],
})
