// The upper half of the Manual page on the engine's own answers (REQ-UI-057): the tabs' prices, the
// chart, the chain, the chart of a strike, the VIX ring and the fill state (REQ-UI-015, -016, -053).
// The ticket and the strip below have their own tests in `manual.spec.ts`.
import { expect, type Page } from '@playwright/test'
import { signIn } from './helpers'
import { chain, changed, chart, large, open, strikeRow, tabs, ticket } from './manualPage'
import { test } from './replay/engine'

type Engine = Parameters<typeof open>[1]

const show = (page: Page, engine: Engine, state: string, options?: Parameters<typeof open>[3]): Promise<void> => open(page, engine, `sample-day-${state}`, options)
const CALL_5990 = 'Call 5990, ask 18.90: load it'

test.describe('the upper half of Manual in the afternoon of the sample day', () => {
  test.beforeEach(async ({ page, engine }) => {
    await show(page, engine, 'afternoon')
    await expect(chain(page).getByRole('grid')).toBeVisible()
  })

  test('has a tab for each instrument that can be traded, with the price and the change of the engine, and says the figures are invented', async ({ page }) => {
    await expect(tabs(page).getByRole('tab')).toHaveCount(3)
    await expect(tabs(page).getByRole('tab', { name: /SPX/ })).toContainText('6,006.14')
    await expect(tabs(page).getByRole('tab', { name: /SPX/ })).toContainText('+0.26%')
    await expect(tabs(page).getByRole('tab', { name: /SPY/ })).toContainText('—')
    await expect(tabs(page).getByRole('tab', { name: /SPY/ }).getByRole('img', { name: 'Feed Down' })).toBeVisible()
    await expect(page.getByRole('note').filter({ hasText: 'SYNTHETIC' })).toBeVisible()
  })

  test('shows the chain of the engine with the spot, the expiry, the at-the-money strike, Moxy and how old the Greeks are', async ({ page }) => {
    for (const text of ['Spot 6,006.14', 'Expiry 2027-03-10', 'ATM IV C 15.5% · P 15.5%', 'SPOT 6,006.14']) await expect(chain(page)).toContainText(text)
    await expect(chain(page).getByText(/^LIVE · Greeks \d+s old$/)).toBeVisible()
    await expect(chain(page).getByRole('row')).toHaveCount(11)
    await expect(chain(page).getByRole('row').filter({ hasText: 'ATM' })).toContainText('6005')
    const row = strikeRow(page, 5990)
    await expect(row.locator('[data-right="C"]')).toHaveAttribute('data-itm', 'true')
    await expect(row.locator('[data-right="P"]')).toHaveAttribute('data-itm', 'false')
  })

  test('draws the instrument from the engine’s bars, and names their source', async ({ page }) => {
    await expect(chart(page).getByRole('img', { name: 'Candles, 209 bars' })).toBeVisible()
    await expect(chart(page).getByText('Source: invented sample data.')).toBeInViewport()
    await chart(page).getByRole('group', { name: 'Timeframe' }).getByRole('button', { name: '5m', exact: true }).click()
    await expect(chart(page).getByRole('img', { name: 'Candles, 41 bars' })).toBeVisible()
  })

  test('chooses a strike by a click and gives the ticket that contract with the bid and the ask of the chain', async ({ page }) => {
    await chain(page).getByRole('button', { name: CALL_5990 }).click()
    const loaded = ticket(page).getByLabel('Loaded contract')
    for (const text of ['SPX 5990 Call', 'bid 18.40', 'ask 18.90']) await expect(loaded).toContainText(text)
    await expect(strikeRow(page, 5990)).toHaveAttribute('data-chosen', 'true')
  })

  test('draws the chosen contract, in the page and large, from the bars of that contract alone', async ({ page }) => {
    await chain(page).getByRole('button', { name: 'Open the chart of SPX 5990 Call' }).click()
    for (const text of ['SPX 5990 Call', 'Δ 0.88', 'B 18.40', 'A 18.90', 'Mid 18.65', 'Source: invented sample data.']) await expect(large(page)).toContainText(text)
    await expect(large(page).getByRole('img', { name: 'Candles, 104 bars' })).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(large(page)).toBeHidden()
    await chart(page).getByRole('group', { name: 'Chart source' }).getByRole('button', { name: 'SPX 5990 Call' }).click()
    await expect(chart(page).getByRole('img', { name: 'Candles, 104 bars' })).toBeVisible()
  })

  test('shows the VIX of the engine, and no trend', async ({ page }) => {
    await expect(page.getByRole('img', { name: 'VIX 15.51: between 15 and 20' })).toBeVisible()
    await expect(page.getByRole('img', { name: 'Intellect gives no trend here yet.' })).toContainText('—')
  })

  test('says of an instrument without options that there is no chain and no bars, and shows no figure of another', async ({ page }) => {
    await tabs(page).getByRole('tab', { name: /SPY/ }).click()
    await expect(chain(page)).toContainText('No SPY options that expire today are loaded, so there is no chain.')
    await expect(chart(page)).toContainText('There are no bars of SPY yet.')
    await expect(page.getByRole('status').filter({ hasText: 'No SPY options are loaded right now. New SPY entries wait for them.' })).toBeVisible()
    await expect(chain(page)).not.toContainText('6,006.14')
  })
})

test('before the open the bars are stored history, shaded and said so', async ({ page, engine }) => {
  await show(page, engine, 'before-the-open')
  await expect(chart(page).getByRole('img', { name: 'Candles, 390 bars' })).toBeVisible()
  await expect(chart(page)).toContainText('Shaded bars are stored history; the others were seen live.')
  await expect(chart(page).locator('svg rect[class*="history"]')).toHaveCount(390)
})

test('after the close the chain says that its feed is down', async ({ page, engine }) => {
  await show(page, engine, 'over')
  await expect(chain(page).getByText(/^DOWN · /)).toBeVisible()
  await expect(tabs(page).getByRole('tab', { name: /SPX/ }).getByRole('img', { name: 'Feed Down' })).toBeVisible()
})

test('a failed refresh keeps the chain and marks it STALE', async ({ page, engine }) => {
  let lost = false
  await show(page, engine, 'afternoon', { before: (command) => (lost && command === 'market_chain' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(chain(page).getByRole('grid')).toBeVisible()
  lost = true
  await expect(chain(page).getByText('STALE', { exact: true })).toBeVisible()
  await expect(chain(page).getByRole('status')).toContainText(/^Intellect gave no answer that this page can read\. These figures are \d+ seconds old\.$/)
  await expect(chain(page)).toContainText('Spot 6,006.14')
  lost = false
  await expect(chain(page).getByText(/^LIVE · /)).toBeVisible()
})

test('a chain that was never answered says so, and the ticket still stands', async ({ page, engine }) => {
  await show(page, engine, 'afternoon', { before: (command) => (command === 'market_chain' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(chain(page).getByRole('alert')).toContainText('The chain could not be loaded. Intellect gave no answer that this page can read.')
  await expect(ticket(page)).toBeVisible()
})

test('a price that was never answered is marked, and no price stands for it', async ({ page, engine }) => {
  await show(page, engine, 'afternoon', { before: (command) => (command === 'subscribe' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(tabs(page).getByRole('tab', { name: /SPX/ }).getByRole('img', { name: 'Price feed not answered' })).toBeVisible()
  await expect(tabs(page).getByRole('tab', { name: /SPX/ })).not.toContainText('6,006.14')
  await expect(page.getByRole('img', { name: /^VIX 15\.51.*This price is not current\./ })).toBeVisible()
})

test('a fill state that is not answered any more is marked old', async ({ page, engine }) => {
  test.setTimeout(60_000)
  let lost = false
  await show(page, engine, 'afternoon', { before: (command) => (lost && command === 'market_history_readiness' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(chain(page).getByRole('grid')).toBeVisible()
  lost = true
  await expect(page.getByRole('status').filter({ hasText: /These figures are \d+ seconds old\./ })).toBeVisible({ timeout: 20_000 })
})

test('draws no bars that the engine answered for another contract than the one asked for', async ({ page, engine }) => {
  await open(page, engine, changed('market.bars', (answer, request) => { if (request.contract_id !== undefined) answer.contract_id = 'another contract' }))
  await chain(page).getByRole('button', { name: 'Open the chart of SPX 5990 Call' }).click()
  await expect(large(page)).toContainText('The chart could not be loaded. The answer of Intellect did not fit what was asked.')
  await expect(large(page).getByRole('img', { name: /^Candles/ })).toHaveCount(0)
})

test('says how far the history of the instrument on screen is filled, and that new entries wait for it', async ({ page, engine }) => {
  await open(page, engine, changed('market.history_readiness', (answer) => {
    answer.instruments = (answer.instruments as Record<string, unknown>[]).map((i) => (i.symbol === 'SPX' ? { ...i, entries_open: false, complete: 21 } : i))
  }))
  await expect(page.getByRole('status').filter({ hasText: 'History: 21 of 22 contracts complete. New SPX entries wait for the rest.' })).toBeVisible()
})

test('shows no figure while nobody knows where the figures come from', async ({ page, engine }) => {
  await show(page, engine, 'afternoon', { before: (command) => (command === 'market_history_readiness' ? Promise.reject(new Error('gone')) : undefined) })
  const why = 'Intellect gave no answer that this page can read.'
  await expect(chain(page).getByRole('alert')).toHaveText(`${why} Nobody can say where the figures come from, so none is shown.`)
  await expect(chart(page)).toContainText(`The chart could not be loaded. ${why}`)
  await expect(tabs(page).getByRole('tab', { name: /SPX/ })).not.toContainText('6,006.14')
  await expect(page.locator('main')).not.toContainText('6,006.14')
  await expect(page.getByRole('img', { name: /^Candles/ })).toHaveCount(0)
})

test('in a plain browser the page says that it needs the app, and shows no ticket and no figure', async ({ page }) => {
  await signIn(page)
  await page.goto('/#manual-orders')
  await expect(page.getByRole('status').filter({ hasText: 'needs the Intellect app' })).toBeVisible()
  for (const part of [ticket(page), tabs(page), page.getByRole('grid'), page.getByRole('table')]) await expect(part).toHaveCount(0)
})
