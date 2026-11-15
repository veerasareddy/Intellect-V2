// Visits each kept V1 page on the mock backend and records which routes it still needs.
import { expect, test } from '@playwright/test'

export const KEPT = ['health', 'manual-orders', 'positions', 'spread-manager', 'portfolio-risk', 'wealth', 'trade-center', 'review', 'config'] as const
const SHOTS = (globalThis as unknown as { process?: { env: Record<string, string | undefined> } }).process?.env.SHOTS_DIR

test('probe every kept page', async ({ page }) => {
  test.setTimeout(180_000)
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(String(e).slice(0, 200)))
  await page.goto('/login')
  await page.waitForTimeout(1500)
  await page.locator('input[type="text"]').first().fill('veera')
  await page.locator('input[type="password"]').first().fill('mock')
  await page.locator('input[type="password"]').first().press('Enter')
  await page.waitForTimeout(2500)
  const report: Record<string, string[]> = {}
  let before: string[] = await page.evaluate(() => window.__mockMissing.slice())
  report['login+boot'] = before
  for (const p of KEPT) {
    await page.evaluate((h) => { window.location.hash = h }, p)
    await page.waitForTimeout(3000)
    const now: string[] = await page.evaluate(() => window.__mockMissing.slice())
    report[p] = now.filter((x) => !before.includes(x))
    before = now
    if (SHOTS) await page.screenshot({ path: `${SHOTS}/${p}.png`, fullPage: true })
  }
  console.log('MISSING', JSON.stringify(report, null, 1))
  console.log('ERRORS', JSON.stringify([...new Set(errors)].slice(0, 15), null, 1))
  console.log('BLOCKED', JSON.stringify(await page.evaluate(() => window.__intellectBlocked)))
  expect(true).toBe(true)
})
