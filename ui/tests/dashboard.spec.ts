import { expect, test, type Page } from '@playwright/test'
import { changeStub, signIn, stubApi } from './helpers'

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
  test('answers the one question first: safe to trade, and what was checked behind it', async ({ page }) => {
    const verdict = page.getByRole('region', { name: 'Is it safe to trade' })
    await expect(verdict.getByRole('status')).toHaveText(/SAFE TO TRADE|NOT SAFE TO TRADE|MARKET CLOSED/)
    await verdict.getByText('What was checked').click()
    await expect(verdict.getByText('Price:')).toBeVisible()
  })
  test('says how fresh the check is, and leaves the environment and the kill switch to the top bar', async ({ page }) => {
    const verdict = page.getByRole('region', { name: 'Is it safe to trade' })
    await expect(verdict).toContainText(/checked \d+s ago/)
    await expect(verdict.getByRole('button', { name: /kill switch/i })).toHaveCount(0)
    await expect(verdict).not.toContainText(/PAPER|DRY RUN/)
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
  test('does not cover the page title with the top bar', async ({ page }) => {
    const bar = await page.getByRole('region', { name: 'Top bar' }).boundingBox()
    const title = await page.getByRole('heading', { level: 1, name: /Dashboard/ }).boundingBox()
    expect(bar).not.toBeNull()
    expect(title).not.toBeNull()
    if (bar !== null && title !== null) expect(bar.y + bar.height).toBeLessThanOrEqual(title.y + 2)
  })
  test('the header says what is running, in words', async ({ page }) => {
    await expect(page.getByRole('heading', { level: 1, name: /Dashboard/ })).toBeVisible()
    for (const text of ['Runtime Running', 'IBKR Connected', 'Feed LIVE', 'Source: RUNTIME']) {
      await expect(page.getByText(text, { exact: true }).first()).toBeVisible()
    }
  })

  test('in a browser the top bar knows no engine: unknown, and nothing but Sign out to press', async ({ page }) => {
    const bar = page.getByRole('region', { name: 'Top bar' })
    await expect(bar).toContainText('ENVIRONMENT UNKNOWN')
    await expect(bar).not.toContainText('PAPER')
    await expect(bar).toContainText('NO ENGINE IN A BROWSER')
    for (const name of ['Kill switch', 'Turn Dry Run on', 'Restart system', 'Shutdown system']) await expect(bar.getByRole('button', { name })).toBeDisabled()
  })

  test('hovering the instrument chart shows time, price and change', async ({ page }) => {
    const chart = page.getByRole('img', { name: 'Price trend' })
    await chart.hover()
    await expect(page.getByRole('status').filter({ hasText: /[+-]\d+\.\d\d/ })).toBeVisible()
  })

  test('signing out from the top bar returns to login', async ({ page }) => {
    await page.getByRole('button', { name: 'Sign out' }).click()
    await expect(page.getByLabel('Password', { exact: true })).toBeVisible()
  })

  test('remembers the last snapshot so a reload shows data at once', async ({ page }) => {
    await expect(page.getByRole('region', { name: 'Is it safe to trade' })).toBeVisible()
    await page.reload()
    await expect(page.getByRole('heading', { level: 2, name: /Prices/ })).toBeVisible({ timeout: 3000 })
  })
})
test.describe('dashboard when a refresh fails', () => {
  test('keeps the last figures, says they may be old, and does not call it safe while the positions are unknown', async ({ page }) => {
    await stubApi(page, { '/api/positions': 'passthrough' })
    await signIn(page)
    const verdict = page.getByRole('region', { name: 'Is it safe to trade' })
    await expect(verdict.getByRole('status')).toHaveText(/^(SAFE TO TRADE|MARKET CLOSED)$/)
    await expect(page.getByText(/Showing the last figures received/)).toHaveCount(0)
    await changeStub(page, '/api/positions', 'offline')
    await expect(page.getByText(/Showing the last figures received/)).toBeVisible({ timeout: 12_000 })
    await expect(page.getByRole('list', { name: 'The day at a glance' })).toBeVisible()
    await expect(verdict.getByRole('status')).toHaveText('NOT SAFE TO TRADE')
    await expect(verdict.getByRole('list', { name: 'What holds up new entries' })).toContainText('not known yet')
  })
})
