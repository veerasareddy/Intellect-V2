import { expect, test, type Page } from '@playwright/test'
import { changeStub, signIn, stubApi } from './helpers'

const dialog = (page: Page, name: string) => page.getByRole('dialog', { name })

test.describe('dashboard', () => {
  test.beforeEach(async ({ page }) => { await signIn(page) })

  const details = (page: Page) => page.getByRole('region', { name: 'Live details' })
  const tab = async (page: Page, name: string): Promise<void> => { await details(page).getByRole('tab', { name }).click() }
  test('keeps every panel V1 had, under Live details, with live data and no console errors', async ({ page }) => {
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    page.on('console', (msg) => { if (msg.type() === 'error') problems.push(msg.text()) })
    for (const title of [/Prices/, /Trading Instrument/, /Options Chain/]) await expect(page.getByRole('heading', { level: 2, name: title })).toBeVisible()
    await expect(page.getByRole('cell', { name: '5,9', exact: false }).first()).toBeVisible()
    await tab(page, 'Candles and flow')
    for (const title of [/Candles/, /0DTE FLOW/]) await expect(page.getByRole('heading', { level: 2, name: title })).toBeVisible()
    await tab(page, 'System')
    for (const title of [/Market Data/, /System/]) await expect(page.getByRole('heading', { level: 2, name: title })).toBeVisible()
    await expect(page.getByText('TRADING SAFE')).toBeVisible()
    await page.getByText('What was checked').click()
    await expect(page.getByText('FEEDS:')).toBeVisible()
    expect(problems).toEqual([])
  })
  test('answers the one question first: safe to trade, with the mode, and what was checked behind it', async ({ page }) => {
    const verdict = page.getByRole('region', { name: 'Is it safe to trade' })
    await expect(verdict.getByRole('status')).toHaveText(/SAFE TO TRADE|NOT SAFE TO TRADE|MARKET CLOSED/)
    await expect(verdict).toContainText('PAPER')
    await verdict.getByText('What was checked').click()
    await expect(verdict.getByText('Price:')).toBeVisible()
  })
  test('says how fresh the check is, and what the kill switch does before it is pressed', async ({ page }) => {
    const verdict = page.getByRole('region', { name: 'Is it safe to trade' })
    await expect(verdict).toContainText(/checked \d+s ago/)
    await expect(verdict).toContainText('Stops new entries. Exits and cancels keep working.')
    await expect(page.getByText('everything V1 showed, one press away')).toBeVisible()
  })
  test('has the five health tiles, each with one value and what it says', async ({ page }) => {
    const tiles = page.getByRole('list', { name: 'Health' })
    await expect(tiles.getByRole('listitem')).toHaveCount(5)
    for (const label of ['Engine', 'Market data', 'Brokers', 'Option history', 'Protection']) await expect(tiles.getByRole('listitem').filter({ hasText: label })).toBeVisible()
    await expect(tiles).toContainText('Running')
    await expect(tiles).toContainText('connected')
    await expect(tiles.getByRole('listitem').filter({ hasText: 'Option history' })).toContainText(/Ready|%/)
    await expect(tiles.getByRole('listitem').filter({ hasText: 'Option history' })).toContainText(/strikes ready · \d+ left out/)
  })
  test('shows the day at a glance and each figure opens the page that owns it', async ({ page }) => {
    const today = page.getByRole('list', { name: 'The day at a glance' })
    for (const label of ["Today's result", 'Open P/L now', 'Daily loss used', 'Open positions', 'Working orders', 'Open spreads', 'Plan week']) await expect(today.getByRole('listitem').filter({ hasText: label })).toBeVisible()
    await expect(today.getByRole('listitem').filter({ hasText: 'Daily loss used' })).toContainText(/of \$[\d,]+|no daily limit/)
    await today.getByRole('button', { name: /Plan week/ }).click()
    await expect(page).toHaveURL(/#wealth$/)
  })
  test('says what is running and lists the last closed trades, each opening its story', async ({ page }) => {
    const running = page.getByRole('region', { name: 'What is running' })
    await expect(running).toContainText(/scanners? and \d strateg(y|ies) running/)
    await expect(running).toContainText('SPX strikes · DAY shield')
    await running.getByRole('button', { name: /Open the Studio/ }).click()
    await expect(page).toHaveURL(/#config\?section=studio$/)
    await expect(page.getByRole('region', { name: 'Scanner & Strategy Studio' })).toBeVisible()
  })
  test('lists the last five closed trades', async ({ page }) => {
    const recent = page.getByRole('region', { name: 'Recent trades' })
    await expect(recent.getByRole('row')).toHaveCount(6)
    await recent.getByRole('button', { name: /Open the story of trade/ }).first().click()
    await expect(page).toHaveURL(/#trade-center/)
  })
  test('engages the kill switch only after asking, then says entries are blocked, and releases it the same way', async ({ page }) => {
    const verdict = page.getByRole('region', { name: 'Is it safe to trade' })
    await verdict.getByRole('button', { name: 'Engage kill switch' }).click()
    await expect(dialog(page, 'Engage the kill switch?')).toBeVisible()
    await dialog(page, 'Engage the kill switch?').getByRole('button', { name: 'Cancel' }).click()
    await expect(verdict.getByRole('button', { name: 'Engage kill switch' })).toBeVisible()
    await verdict.getByRole('button', { name: 'Engage kill switch' }).click()
    await dialog(page, 'Engage the kill switch?').getByRole('button', { name: 'Engage kill switch' }).click()
    await expect(verdict.getByRole('status')).toHaveText('NOT SAFE TO TRADE', { timeout: 8000 })
    await expect(verdict.getByRole('list', { name: 'What holds up new entries' })).toContainText('Kill switch')
    await expect(verdict).toContainText('Kill switch ON')
    await verdict.getByRole('button', { name: 'Release kill switch' }).click()
    await dialog(page, 'Release the kill switch?').getByRole('button', { name: 'Release kill switch' }).click()
    await expect(verdict).toContainText('Kill switch off', { timeout: 8000 })
    await expect(verdict.getByRole('status')).not.toHaveText('NOT SAFE TO TRADE')
  })
  test('does not cover the page title with the control bar', async ({ page }) => {
    const bar = await page.getByRole('button', { name: 'Restart system' }).boundingBox()
    const title = await page.getByRole('heading', { level: 1, name: /Dashboard/ }).boundingBox()
    expect(bar).not.toBeNull()
    expect(title).not.toBeNull()
    if (bar !== null && title !== null) expect(bar.y + bar.height).toBeLessThanOrEqual(title.y + 2)
  })
  test('the header says what is running, in words', async ({ page }) => {
    await expect(page.getByRole('heading', { level: 1, name: /Dashboard/ })).toBeVisible()
    for (const text of ['PAPER', 'Runtime Running', 'IBKR Connected', 'Feed LIVE', 'Source: RUNTIME']) {
      await expect(page.getByText(text, { exact: true }).first()).toBeVisible()
    }
  })

  test('the quick links in the header open other pages', async ({ page }) => {
    await page.getByRole('navigation', { name: 'Quick links' }).getByRole('button', { name: /Portfolio/ }).click()
    await expect(page).toHaveURL(/#portfolio-risk$/)
  })

  test('hovering the instrument chart shows time, price and change', async ({ page }) => {
    const chart = page.getByRole('img', { name: 'Price trend' })
    await chart.hover()
    await expect(page.getByRole('status').filter({ hasText: /[+-]\d+\.\d\d/ })).toBeVisible()
  })

  test('turning Dry Run on needs no confirmation, and simulating live needs two', async ({ page }) => {
    await page.getByRole('button', { name: /Enable Dry Run/ }).click()
    await expect(page.getByText(/DRY RUN ACTIVE/)).toBeVisible({ timeout: 10_000 })

    await page.getByRole('button', { name: /Simulate Live Mode/ }).click()
    await expect(dialog(page, 'Simulate LIVE mode?')).toBeVisible()
    await dialog(page, 'Simulate LIVE mode?').getByRole('button', { name: 'Continue' }).click()
    await expect(dialog(page, 'Confirm again')).toBeVisible()
    await dialog(page, 'Confirm again').getByRole('button', { name: 'Cancel' }).click()
    await expect(page.getByText(/DRY RUN ACTIVE/)).toBeVisible()
  })

  test('cancelling the first live-mode confirmation changes nothing', async ({ page }) => {
    await page.getByRole('button', { name: /Enable Dry Run/ }).click()
    await expect(page.getByText(/DRY RUN ACTIVE/)).toBeVisible({ timeout: 10_000 })
    await page.getByRole('button', { name: /Simulate Live Mode/ }).click()
    await dialog(page, 'Simulate LIVE mode?').getByRole('button', { name: 'Cancel' }).click()
    await expect(page.getByText(/DRY RUN ACTIVE/)).toBeVisible()
  })

  test('Escape closes a confirmation without acting', async ({ page }) => {
    await page.getByRole('button', { name: 'Shutdown system' }).click()
    await expect(dialog(page, 'Shutdown the system?')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(dialog(page, 'Shutdown the system?')).toBeHidden()
  })

  test('signing out from the control bar returns to login', async ({ page }) => {
    await page.getByRole('button', { name: 'Sign out' }).click()
    await expect(page.getByLabel('Username', { exact: true })).toBeVisible()
  })

  test('remembers the last snapshot so a reload shows data at once', async ({ page }) => {
    await expect(page.getByRole('region', { name: 'Is it safe to trade' })).toBeVisible()
    await page.reload()
    await expect(page.getByRole('heading', { level: 2, name: /Prices/ })).toBeVisible({ timeout: 3000 })
  })
})
test.describe('dashboard when a refresh fails', () => {
  test('keeps the last figures, says they may be old, and does not call it safe while the kill switch state is unknown', async ({ page }) => {
    await stubApi(page, { '/api/positions': 'passthrough' })
    await signIn(page)
    const verdict = page.getByRole('region', { name: 'Is it safe to trade' })
    await expect(verdict.getByRole('status')).toHaveText(/^(SAFE TO TRADE|MARKET CLOSED)$/)
    await expect(page.getByText(/Showing the last figures received/)).toHaveCount(0)
    await changeStub(page, '/api/positions', 'offline')
    await expect(page.getByText(/Showing the last figures received/)).toBeVisible({ timeout: 12_000 })
    await expect(page.getByRole('list', { name: 'The day at a glance' })).toBeVisible()
    await expect(verdict.getByRole('status')).toHaveText('NOT SAFE TO TRADE')
    await expect(verdict.getByRole('list', { name: 'What holds up new entries' })).toContainText('state not known yet')
    await expect(verdict).toContainText('Kill switch not known')
  })
})
