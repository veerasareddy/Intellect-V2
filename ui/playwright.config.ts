import { defineConfig, devices } from '@playwright/test'

// CI tests the built pages, several at once: much faster than one worker against the development server. Locally the
// development server is used (or the one already running), one test at a time.
const ci = Boolean(process.env.CI)

/** The pages that have moved to the engine are also checked in smaller windows (REQ-TEST-010). */
const moved = (name: string, width: number, height: number) =>
  ({ name, testMatch: 'a11y/**/*.spec.ts', use: { ...devices['Desktop Chrome'], viewport: { width, height } } })

export default defineConfig({
  testDir: './tests',
  workers: ci ? 2 : 1,
  expect: { timeout: 10_000 },
  reporter: [['list']],
  use: { baseURL: 'http://127.0.0.1:5373' },
  // The built pages keep React's development warnings (a missing `key` and the like): the "no console errors" tests rely on them.
  webServer: { command: ci ? 'npx vite build --mode development && npx vite preview --host 127.0.0.1 --port 5373 --strictPort' : 'npx vite', env: { NODE_ENV: 'development' }, url: 'http://127.0.0.1:5373/', reuseExistingServer: !ci, timeout: 60_000 },
  projects: [
    { name: 'desktop', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } } },
    moved('1280', 1280, 800),
    moved('smallest', 1024, 700),
  ],
})
