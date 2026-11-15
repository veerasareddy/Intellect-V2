import { defineConfig, devices } from '@playwright/test'
export default defineConfig({
  testDir: './tests/e2e',
  workers: 1,
  reporter: [['list']],
  use: { baseURL: 'http://127.0.0.1:5373' },
  // Starts the mock UI if it is not already running (reuses `npm run dev` when it is).
  webServer: { command: 'npx vite', url: 'http://127.0.0.1:5373/login', reuseExistingServer: true, timeout: 60_000 },
  projects: [{ name: 'd', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } } }],
})
