// The Analytics page on the engine's own recording: a played day with one trade.
import { expect, type Page } from '@playwright/test'
import { playedDay } from './playedDay'
import { test } from './replay/engine'

const open = async (page: Page) => {
  await page.goto('/#review')
  await expect(page.getByRole('heading', { level: 1, name: 'Analytics' })).toBeVisible()
}

test.describe('analytics on the engine', () => {
  test.beforeEach(async ({ page, engine }) => {
    await engine.play('trade-story')
    await playedDay(page)
  })

  // Portfolio first: the recording holds no leaving of the three topics that Analytics follows.
  test('shows the same figures as Portfolio for the same trade, with the sample size', async ({ page }) => {
    await page.goto('/#portfolio-risk')
    await expect(page.getByRole('complementary', { name: 'Trade results and statistics' })).toContainText('Total P/L+$116.70')
    await open(page)
    const kpis = page.getByRole('region', { name: 'Headline statistics' })
    await expect(kpis).toContainText('+$116.70Net P&L1 trade')
    await expect(kpis).toContainText('100.0%Win rate1 W · 0 L · 0 flat · few trades')
    await expect(kpis).toContainText('no lossesProfit factor')
    await expect(page.getByText(/Counts final and revised receipts, in USD/)).toBeVisible()
    await expect(page.getByText(/Dry-run trades are simulated/)).toBeVisible()
  })

  test('shows the three sections, and no figure for a wealth plan', async ({ page }) => {
    await open(page)
    for (const name of ['Strategy performance', 'Scanner performance', 'Cumulative P&L', 'Breakdown', 'Risk and streaks', 'Wealth journey']) await expect(page.getByRole('heading', { level: 2, name })).toBeVisible()
    await expect(page.getByText('Intellect keeps no wealth plan yet')).toBeVisible()
    await page.getByRole('tab', { name: 'Timing and context' }).click()
    for (const name of ['Entry time window', 'VIX at entry', 'How trades closed', 'Blocked signals']) await expect(page.getByRole('heading', { level: 2, name })).toBeVisible()
    await expect(page.getByText('Entry time, ET')).toBeVisible()
    await page.getByRole('tab', { name: 'Execution' }).click()
    await expect(page.getByText(/answers instantly/)).toBeVisible()
  })

  test('keeps the books apart', async ({ page }) => {
    await open(page)
    await page.getByRole('group', { name: 'Book' }).getByRole('button', { name: 'Paper' }).click()
    const kpis = page.getByRole('region', { name: 'Headline statistics' })
    await expect(kpis).toContainText('—Net P&L0 trades')
    await expect(page.getByText('No counted trades in this range and book.').first()).toBeVisible()
  })
})
