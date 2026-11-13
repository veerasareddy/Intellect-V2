// Phase 1 prototype end-to-end checks (REQ-MOCK-001, REQ-UI-002 … REQ-UI-047).
// Runs against the dev server on 127.0.0.1:5273 with the in-browser mock engine.
import AxeBuilder from '@axe-core/playwright'
import { expect, test, type Page } from '@playwright/test'

const PAGES = ['dashboard', 'manual', 'positions', 'spreads', 'portfolio', 'wealth', 'tracking', 'logs', 'config'] as const
const SHOTS = (globalThis as unknown as { process?: { env: Record<string, string | undefined> } }).process?.env.SHOTS_DIR
test.setTimeout(90_000)

async function enter(page: Page, query = '') {
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(String(e)))
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()) })
  await page.goto(`/${query}#dashboard`)
  await page.getByTestId('login-submit').click()
  for (let i = 0; i < 5; i++) await page.getByTestId('first-run-next').click()
  await page.getByTestId('first-run-done').click()
  await expect(page.getByTestId('page-dashboard')).toBeVisible()
  return errors
}
const blocked = (page: Page) => page.evaluate(() => (window as unknown as { __intellectBlocked?: string[] }).__intellectBlocked ?? null)
const shot = async (page: Page, name: string) => { if (SHOTS) await page.screenshot({ path: `${SHOTS}/${name}.png`, fullPage: true }) }

test('login page', async ({ page }) => {
  await page.goto('/#dashboard')
  await expect(page.getByTestId('login-submit')).toBeVisible()
  await shot(page, '01-login')
})

test('all 9 pages render on mock data with no errors and no network escapes', async ({ page }) => {
  const errors = await enter(page)
  let n = 2
  for (const p of PAGES) {
    await page.getByTestId(`nav-${p}`).click()
    const root = page.getByTestId(`page-${p}`)
    await expect(root).toBeVisible()
    await expect(page.getByTestId('sim-banner')).toContainText('SIMULATED DATA')
    await page.waitForTimeout(700)
    await shot(page, `${String(n++).padStart(2, '0')}-${p}`)
  }
  expect(await blocked(page)).toEqual([])
  expect(errors).toEqual([])
})

test('spreads never appear on Positions or Trade Logs, and live on the Spread Manager', async ({ page }) => {
  await enter(page)
  await page.getByTestId('nav-positions').click()
  await expect(page.getByTestId('page-positions').getByTestId('spreads-table')).toHaveCount(0)
  await page.getByTestId('nav-logs').click()
  await expect(page.getByTestId('page-logs').locator('td', { hasText: 'SPREAD' })).toHaveCount(0)
  await page.getByTestId('nav-spreads').click()
  const sp = page.getByTestId('page-spreads')
  await sp.getByRole('button', { name: /^Open/ }).click()
  await expect(sp.getByTestId('spreads-table')).toBeVisible()
  await shot(page, '10-spreads-open')
  await sp.getByRole('button', { name: /^Logs/ }).click()
  await expect(sp.getByTestId('spread-logs')).toBeVisible()
  await shot(page, '11-spreads-logs')
  await sp.getByRole('button', { name: 'Tracking' }).click()
  await shot(page, '12-spreads-tracking')
})

test('Scalper Grade: two presses send a SPX buy; arming shows the Dry Run note', async ({ page }) => {
  await enter(page)
  await page.getByTestId('nav-manual').click()
  const m = page.getByTestId('page-manual')
  await expect(m.getByTestId('tab-SPX')).toHaveAttribute('aria-selected', 'true')
  const buy = m.getByTestId('buy-btn')
  await expect(buy).toHaveText(/^BUY \d+ @/, { timeout: 10_000 })
  await buy.click()
  await expect(buy).toHaveText(/^CONFIRM BUY/)
  await expect(m.getByTestId('arm-note')).toContainText('even with Dry Run on')
  await shot(page, '13-manual-armed')
  await buy.click()
  await expect(m.getByTestId('last-order')).toContainText(/ack \d+ ms/, { timeout: 10_000 })
  await shot(page, '14-manual-sent')
})

test('Scalper Grade keyboard: 4 picks delta .40, B arms, Esc disarms', async ({ page }) => {
  await enter(page)
  await page.getByTestId('nav-manual').click()
  const m = page.getByTestId('page-manual')
  await expect(m.getByTestId('buy-btn')).toHaveText(/^BUY/, { timeout: 10_000 })
  await page.locator('body').press('4')
  await expect(m.getByTestId('delta-0.4')).toHaveAttribute('aria-pressed', 'true')
  await expect(m.getByTestId('buy-btn')).toHaveText(/^BUY/, { timeout: 10_000 })
  await page.locator('body').press('b')
  await expect(m.getByTestId('buy-btn')).toHaveText(/^CONFIRM/)
  await page.locator('body').press('Escape')
  await expect(m.getByTestId('buy-btn')).toHaveText(/^BUY/)
})

test('spread ticket sizes from the wealth plan and sends a combo', async ({ page }) => {
  await enter(page)
  await page.getByTestId('nav-spreads').click()
  const sp = page.getByTestId('page-spreads')
  await expect(sp.getByTestId('plan-sizing-note')).toContainText('sizing')
  const submit = sp.getByTestId('spread-submit')
  await expect(submit).toHaveText(/^SELL PUT CREDIT \d+ @/)
  await submit.click()
  await expect(submit).toHaveText(/^CONFIRM/)
  await submit.click()
  await expect(sp.getByTestId('spreads-table')).toBeVisible({ timeout: 10_000 })
})

test('?scenario= loads a deterministic scenario', async ({ page }) => {
  await enter(page, '?scenario=VOG_INSUFFICIENT_DATA_REJECT')
  await expect(page.getByTestId('sim-banner')).toContainText('142/200 bars')
  await page.getByTestId('nav-tracking').click()
  await expect(page.getByTestId('vog-log')).toContainText('INSUFFICIENT_DATA')
})

test('settings: an out-of-range value is refused in plain words, then a valid one saves as a new version', async ({ page }) => {
  await enter(page)
  await page.getByTestId('nav-config').click()
  const cfg = page.getByTestId('page-config')
  await cfg.getByTestId('section-risk_rails').click()
  const field = cfg.getByTestId('cfg-risk.max_open_positions')
  await field.fill('500')
  await expect(cfg.getByTestId('save-bar')).toContainText('1 unsaved change')
  await cfg.getByTestId('apply').click()
  await page.getByTestId('confirm-apply').click()
  await expect(cfg.getByText(/Too high — the most allowed is 100/)).toBeVisible()
  await field.fill('7')
  await cfg.getByTestId('apply').click()
  await page.getByTestId('confirm-apply').click()
  await expect(cfg.getByTestId('save-bar')).toHaveCount(0)
  await expect(cfg.getByTestId('versions')).toContainText('v42')
})

test('wealth tracker shows the V1 growth plan table with the active stage', async ({ page }) => {
  await enter(page)
  await page.getByTestId('nav-wealth').click()
  const w = page.getByTestId('page-wealth')
  await expect(w.getByTestId('wealth-table')).toContainText('⚡ S1')
  await expect(w.getByTestId('wealth-table').locator('tbody tr')).toHaveCount(25)
  await expect(w.getByTestId('week-grade')).toBeVisible()
  await expect(w.getByTestId('wealth-curve').locator('svg')).toBeVisible()
})

test('accessibility: no critical axe violations on any page', async ({ page }) => {
  await enter(page)
  const report: string[] = []
  for (const p of PAGES) {
    await page.getByTestId(`nav-${p}`).click()
    await page.waitForTimeout(300)
    const r = await new AxeBuilder({ page }).include(`[data-testid="page-${p}"]`).analyze()
    for (const v of r.violations.filter((x) => x.impact === 'critical')) report.push(`${p}: ${v.id} (${v.nodes.length})`)
  }
  expect(report).toEqual([])
})
