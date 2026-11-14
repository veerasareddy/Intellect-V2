// Analytics (Review) page on mock data: loads, no failed route, and shows only the kept sections.
import { expect, test } from '@playwright/test'

test('analytics page renders from V2 receipts', async ({ page }) => {
  test.setTimeout(90_000)
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(String(e)))
  await page.goto('/login')
  await page.waitForTimeout(1200)
  await page.locator('input[type="text"]').first().fill('veera')
  await page.locator('input[type="password"]').first().fill('mock')
  await page.locator('input[type="password"]').first().press('Enter')
  await page.waitForTimeout(1500)
  await page.evaluate(() => { window.location.hash = 'review' })
  await page.waitForTimeout(3000)
  await page.screenshot({ path: `${process.env.SHOTS_DIR ?? 'test-results/shots'}/analytics.png`, fullPage: true })

  const body = page.locator('body')
  await expect(body).not.toContainText('Data unavailable')
  await expect(body).toContainText('WEALTH JOURNEY')
  await expect(body).toContainText('STRATEGY PERFORMANCE')
  await expect(body).toContainText('TRADE HISTORY')
  await expect(body).toContainText('Attribution')
  for (const gone of ['CONVERSION FUNNEL', 'BLOCKER ANALYSIS', 'EXCURSION', 'DAILY SYSTEM', 'TRADE HEATMAP', 'Export HTML', 'Timing Intelligence']) await expect(body).not.toContainText(gone)
  for (const r of ['Today', '7 Days', '30 Days']) {
    await page.getByRole('button', { name: r, exact: true }).click()
    await page.waitForTimeout(800)
    await expect(body).not.toContainText('Data unavailable')
  }
  expect(await page.evaluate(() => window.__mockMissing)).toEqual([])
  expect(await page.evaluate(() => window.__intellectBlocked)).toEqual([])
  expect(errors).toEqual([])
})
