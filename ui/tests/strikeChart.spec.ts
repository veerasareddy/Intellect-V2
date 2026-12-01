import { expect, test, type Page } from '@playwright/test'
import { signIn, stubApi } from './helpers'
const open = async (page: Page): Promise<void> => { await page.goto('/#trade-center?tab=strike'); await expect(page.getByRole('region', { name: 'Strike chart' }).or(page.getByRole('heading', { name: 'Strike chart' })).first()).toBeVisible() }
const group = (page: Page, name: string) => page.getByRole('group', { name, exact: true })
test.describe('trade story · strike chart', () => {
  test('shows the call nearest the money with Heikin-Ashi, its averages and Moxy, and says how many bars are stored history and how many were seen live', async ({ page }) => {
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    page.on('console', (msg) => { if (msg.type() === 'error') problems.push(msg.text()) })
    await signIn(page)
    await open(page)
    await expect(page.getByRole('tab', { name: 'Strike chart' })).toHaveAttribute('aria-selected', 'true')
    await expect(page.getByText('SIMULATED DATA').first()).toBeVisible()
    await expect(group(page, 'Side').getByRole('button', { name: 'Call' })).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByLabel('Strike')).toContainText('(at the money)')
    await expect(group(page, 'Indicators').getByRole('button', { name: 'HA' })).toHaveAttribute('aria-pressed', 'true')
    await expect(group(page, 'Indicators').getByRole('button', { name: 'Moxy' })).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByRole('img', { name: /^Candles, \d+ bars$/ })).toBeVisible()
    await expect(page.getByLabel('Where the bars came from')).toContainText(/Showing the latest \d+ bars · \d+ stored history \(shaded\) · \d+ seen live · the call itself, not the index/)
    await expect(page.getByText(/Complete history · \d+ two-minute bars stored/)).toBeVisible()
    expect(problems).toEqual([])
  })
  test('switches to a put, another instrument and another time frame, each showing that option\'s own chart', async ({ page }) => {
    await signIn(page)
    await open(page)
    await group(page, 'Side').getByRole('button', { name: 'Put' }).click()
    await expect(page.getByLabel('Where the bars came from')).toContainText('the put itself')
    await group(page, 'Instrument').getByRole('button', { name: 'ES' }).click()
    await expect(page.getByLabel('Strike')).toContainText('(at the money)')
    await group(page, 'Timeframe').getByRole('button', { name: '5m', exact: true }).click()
    await expect(group(page, 'Timeframe').getByRole('button', { name: '5m', exact: true })).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByRole('img', { name: /^Candles, \d+ bars$/ })).toBeVisible()
  })
  test('says plainly when a strike\'s history is incomplete, and that a scanner skips it', async ({ page }) => {
    await signIn(page)
    await open(page)
    const strike = page.getByLabel('Strike')
    const late = strike.locator('option', { hasText: 'listed late' }).first()
    await strike.selectOption({ value: await late.getAttribute('value') ?? '' })
    await expect(page.getByText(/Listed late, so it has less history than five sessions/)).toBeVisible()
    await expect(page.getByText(/A scanner skips it until it is complete/)).toBeVisible()
  })
  test('says the strikes are unavailable when they cannot be loaded', async ({ page }) => {
    await stubApi(page, { '/api/market/strikes': 'offline' })
    await signIn(page)
    await open(page)
    await expect(page.getByText('Data unavailable. The strikes could not be loaded.')).toBeVisible()
  })
})
