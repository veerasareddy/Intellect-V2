// Real clicks on V1 controls, answered by the V2 mock engine.
import { expect, test } from '@playwright/test'

test('header Dry Run toggle and the option chart popup', async ({ page }) => {
  test.setTimeout(120_000)
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(String(e)))
  page.on('dialog', (d) => void d.accept())
  await page.goto('/login')
  await page.waitForTimeout(1200)
  await page.locator('input[type="text"]').first().fill('veera')
  await page.locator('input[type="password"]').first().fill('mock')
  await page.locator('input[type="password"]').first().press('Enter')
  await page.waitForTimeout(1500)
  await page.evaluate(() => { window.location.hash = 'manual-orders' })
  await page.waitForTimeout(3000)

  await page.getByRole('button', { name: /Enable Dry Run/i }).first().click()
  const confirm = page.getByRole('button', { name: /^(Confirm|Enable|Yes)/i })
  if (await confirm.count()) await confirm.first().click()
  await expect.poll(() => page.evaluate(async () => (await (await fetch('/api/system/safety-status')).json()).dry_run), { timeout: 10_000 }).toBe(true)
  await page.screenshot({ path: `${process.env.SHOTS_DIR ?? 'test-results/shots'}/click-dryrun.png` })

  // Chart icon on the ATM call row → OptionChartModal, fed by /api/health/option-bars-full
  // (fetch is answered in-page, so there is no network response to wait for; read the route directly)
  const icon = page.locator('[title^="View option chart: SPX CALL"]').nth(3)
  const strike = Number((await icon.getAttribute('title'))!.split(' ').pop())
  const body = await page.evaluate(async (k) => (await fetch(`/api/health/option-bars-full?symbol=SPX&strike=${k}&right=C&n=120&timeframe=120`)).json(), strike)
  expect(body.status).toBe('ok')
  expect(body.bars.length).toBeGreaterThan(20)
  await icon.click()
  await page.waitForTimeout(2500)
  await page.screenshot({ path: `${process.env.SHOTS_DIR ?? 'test-results/shots'}/click-chart.png` })

  expect(await page.evaluate(() => window.__mockMissing)).toEqual([])
  expect(await page.evaluate(() => window.__intellectBlocked)).toEqual([])
  expect(errors).toEqual([])
})
