// The Portfolio page on the engine's own recording: a played day with one trade.
import { readFileSync } from 'node:fs'
import { expect } from '@playwright/test'
import { playedDay } from './playedDay'
import { test } from './replay/engine'

test.describe('portfolio on the engine', () => {
  test.beforeEach(async ({ page, engine }) => {
    await engine.play('trade-story')
    await playedDay(page)
    await page.goto('/#portfolio-risk')
    await expect(page.getByRole('heading', { level: 1, name: 'Portfolio & Risk' })).toBeVisible()
  })

  test('shows the brokers that are not linked as a fact and not as offline, and says Spreads are not counted', async ({ page }) => {
    await expect(page.getByRole('region', { name: 'IBKR, not linked' })).toContainText('not linked')
    await expect(page.getByRole('region', { name: 'Tastytrade, not linked' })).toContainText('not linked')
    await expect(page.getByText('No broker linked')).toBeVisible()
    await expect(page.getByText('Broker Offline')).toHaveCount(0)
    await expect(page.getByText('Intellect does not count spreads yet.')).toBeVisible()
  })

  test('lists the closed trade with its receipt, and the statistics of the dry-run book', async ({ page }) => {
    const row = page.getByRole('table').getByRole('row').nth(1)
    for (const text of ['SPX 6015 Call', '$4.70', '$5.90', '+$116.70', '24.8%', '9m 45s', 'Simulator', 'Target', 'Final', 'Dry run']) await expect(row).toContainText(text)
    const figures = page.getByRole('complementary', { name: 'Trade results and statistics' })
    await expect(figures).toContainText('TRADE STATS · Dry run book')
    await expect(figures).toContainText('Total P/L+$116.70')
    await expect(figures).toContainText('1 counted trade.')
    await expect(figures).toContainText('there is no curve')
    await expect(page.getByText('TRADE LOG (1)')).toBeVisible()
  })

  test('opens the study of the trade and closes it with the keyboard', async ({ page }) => {
    await page.getByRole('button', { name: /^Study trade .+: how it was taken/ }).click()
    const dialog = page.getByRole('dialog', { name: /^How trade .+ was taken/ })
    await expect(dialog).toContainText('SPX 6015 Call')
    await page.keyboard.press('Escape')
    await expect(dialog).toBeHidden()
  })

  test('writes the closed trades to a file', async ({ page }) => {
    const download = page.waitForEvent('download')
    await page.getByRole('button', { name: 'Export CSV' }).click()
    const file = await download
    expect(file.suggestedFilename()).toMatch(/^portfolio_\d{4}-\d{2}-\d{2}\.csv$/)
    const text = await (await import('node:fs/promises')).readFile(await file.path(), 'utf8')
    expect(text).toContain('SPX 6015 Call')
    expect(text).toContain('116.70211,USD')
    expect(text).toContain('FINAL,DRY')
  })
})
test('the simulator is not a connected broker', async ({ page, engine }) => {
  const recorded = JSON.parse(readFileSync(new URL('./fixtures/trade-story.json', import.meta.url), 'utf8')) as { exchanges: { line: { op: string } }[] }
  const venues = [{ id: 'ibkr', state: 'DOWN', accounts: [] }, { id: 'sim', state: 'READY', accounts: [] }]
  await engine.play({ exchanges: recorded.exchanges.map((exchange) => (exchange.line.op === 'venues.list' ? { ...exchange, answer: { venues } } : exchange)) })
  await playedDay(page)
  await page.goto('/#portfolio-risk')
  await expect(page.getByText('Broker Offline')).toBeVisible()
  await expect(page.getByText('Broker Connected')).toHaveCount(0)
})
