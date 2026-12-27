import { expect, test } from '@playwright/test'
import { signIn } from './helpers'

test.describe('trade story · strike chart', () => {
  test('in a browser, where there is no engine, draws no chart and offers no strike', async ({ page }) => {
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    page.on('console', (msg) => { if (msg.type() === 'error') problems.push(msg.text()) })
    await signIn(page)
    await page.goto('/#trade-center?tab=strike')
    await expect(page.getByRole('tab', { name: 'Strike chart' })).toHaveAttribute('aria-selected', 'true')
    await expect(page.getByRole('status').filter({ hasText: 'needs the Intellect app' })).toBeVisible()
    await expect(page.getByRole('img', { name: /^Candles/ })).toHaveCount(0)
    await expect(page.getByLabel('Strike')).toHaveCount(0)
    expect(problems).toEqual([])
  })
})
