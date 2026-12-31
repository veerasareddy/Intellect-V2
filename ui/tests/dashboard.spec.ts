// The Dashboard on the engine's own recording: a played day with one trade (M1-76). The safety state
// is the engine's too, as the top bar is told it at sign-in; the mode is the bar's test message
// (`replay/withBar.ts`).
import { readFileSync } from 'node:fs'
import { expect, type Page } from '@playwright/test'
import { dashboardAfterTheDay as opened, playedDay } from './playedDay'
import { test } from './replay/engine'
import { message } from './replay/withBar'
const light = (page: Page, name: string) => page.getByRole('region', { name: 'Readiness' }).getByRole('listitem').filter({ hasText: name })
test.describe('the Dashboard on the engine', () => {
  test.beforeEach(async ({ page, engine }) => {
    await engine.play('dashboard')
    await playedDay(page)
    await opened(page)
  })
  test('says the safety state the engine says, and what is open without protection', async ({ page }) => {
    const safety = page.getByRole('region', { name: 'Is it safe to trade' })
    await expect(safety.getByRole('status')).toHaveText('DEGRADED')
    // No feed and no options of SPY and QQQ are in the sample day, so each has the block of its feed
    // and that of its option history (16 §7).
    const down = (symbol: string) => `${symbol} The market data of ${symbol} is not live: it is DOWN. So no new trade is made on it. Stops and exits go on. This is the rule working. Nothing to do: entries go on when the data is live again. If it lasts, look at the connection in Config, Brokers & Routing FEED_STALE`
    const history = (symbol: string) => `${symbol} The price history of the options of ${symbol} is not complete enough for a new trade. Stops and exits go on. This is the rule working. Nothing to do HISTORY_NOT_READY`
    await expect(safety.getByRole('list', { name: 'What holds up new entries' }).getByRole('listitem')).toHaveText([down('SPY'), down('QQQ'), history('SPY'), history('QQQ')])
    await expect(safety).toContainText('No position is open.')
  })
  test('names what an entry needs, light by light, in the engine’s words (REQ-UI-011)', async ({ page }) => {
    await expect(light(page, 'Engine')).toContainText('Ready')
    await expect(light(page, 'SPX feed')).toContainText('Ready')
    await expect(light(page, 'SPY feed')).toContainText('The market data of SPY is not live: it is DOWN.')
    await expect(light(page, 'SPY feed')).toContainText('(FEED_STALE)')
    await expect(light(page, 'QQQ option history')).toContainText('(HISTORY_NOT_READY)')
    await expect(light(page, 'Dry Run')).toContainText('On: automated entries are simulated')
    await expect(light(page, 'Kill switch')).toContainText('Released')
  })
  test('shows the day of the book that automated entries go to, and each figure opens its page', async ({ page }) => {
    const today = page.getByRole('region', { name: 'The day at a glance' })
    await expect(today).toContainText('Today · Dry Run book')
    await expect(today.getByRole('button', { name: /Today's result/ })).toContainText('+$116.70')
    await expect(today.getByRole('button', { name: /Daily loss used/ })).toContainText('$0.00 of $1,000.00')
    await expect(today.getByRole('button', { name: /Daily loss used/ })).toContainText('0% of the limit')
    await expect(today.getByRole('button', { name: /Open spreads/ })).toContainText('—')
    await today.getByRole('button', { name: /Open positions/ }).click()
    await expect(page).toHaveURL(/#positions$/)
  })
  test('shows the option history of each instrument, no market context, and one link to Options (T-UI-036)', async ({ page }) => {
    const history = page.getByRole('region', { name: 'Option history' })
    await expect(history.getByRole('row', { name: /^SPX/ })).toContainText('100%')
    await expect(history.getByRole('row', { name: /^SPX/ })).toContainText('22 of 22')
    await expect(history.getByRole('row', { name: /^SPX/ })).toContainText('Invented sample data')
    await expect(history.getByRole('row', { name: /^QQQ/ })).toContainText('Wait for 100%')
    for (const word of ['Expected move', 'VIX regime', 'Moxy', 'IV rank']) await expect(page.locator('main')).not.toContainText(word)
    await expect(page.locator('main').getByRole('button', { name: /Options/ })).toHaveCount(1)
    await history.getByRole('button', { name: 'Open Options ›' }).click()
    await expect(page).toHaveURL(/#options-intelligence$/)
  })
  test('lists the closed trade in ET with its story, and what runs with the way to the Studio', async ({ page }) => {
    const recent = page.getByRole('region', { name: 'Recent trades' })
    for (const text of ['Closed (ET)', '11:55:42', 'SPX 6015 Call', '+$116.70']) await expect(recent).toContainText(text)
    const running = page.getByRole('region', { name: 'What is running' })
    await expect(running).toContainText('4 scanners and 1 strategy running.')
    await expect(running).toContainText('SPX calls and puts from the two option price scanners')
    await recent.getByRole('button', { name: /Open the story of trade/ }).first().click()
    await expect(page).toHaveURL(/#trade-center/)
  })
  test('has no market strip, no 0DTE flow, and no instrument or broker that is out of scope', async ({ page }) => {
    const main = page.locator('main')
    for (const word of ['0DTE', 'Tradier', 'Schwab', 'Candles', 'Live details']) await expect(main).not.toContainText(word)
    for (const symbol of [/\bES\b/, /\bNQ\b/, /\bIWM\b/]) await expect(main).not.toContainText(symbol)
  })
})
// TEST MESSAGES: what the engine sends on `health` and `latency` is not the same in two recordings, for
// its own thread measures once a second. These rows are those of one recording of this day.
const HEALTH = {
  readiness: [{ item: 'ENGINE', missing: null }],
  feeds: [{ instrument: 'SPX', age_ms: 2000 }, { instrument: 'SPY', age_ms: null }],
  invariants: [
    { invariant: 'journal_append_failures', scope: 'PLATFORM', tier: 'HALT', target: '0', warning: null, critical: '≥ 1', reading: { level: 'ON_TARGET', value: '0' } },
    { invariant: 'feed_stale_instruments', scope: 'PLATFORM', tier: 'HEAL', target: '0', warning: '1', critical: '≥ 2', reading: { level: 'CRITICAL', value: '2' } },
    { invariant: 'fill_to_protection_p999', scope: 'PLATFORM', tier: 'REPORT', target: '≤ 35 ms', warning: '20 ms', critical: '35 ms', reading: { level: 'NOT_MEASURED' } },
  ],
  doctor: null,
}
const LATENCY = { stages: [] }
const DIAGNOSTICS = ['health', 'latency']
test('opens Diagnostics with the invariants, the feeds, the latency per stage and Doctor, as the engine says them (REQ-UI-014)', async ({ page, engine }) => {
  const recorded = JSON.parse(readFileSync(new URL('./fixtures/dashboard.json', import.meta.url), 'utf8')) as { exchanges: object[] }
  await engine.play({ exchanges: [
    ...recorded.exchanges,
    { line: { op: 'subscribe', topics: DIAGNOSTICS }, answer: null, events: [message('health', HEALTH), message('latency', LATENCY)] },
    { line: { op: 'unsubscribe', topics: DIAGNOSTICS }, answer: null, events: [] },
  ] })
  await playedDay(page)
  await opened(page)
  await page.getByRole('button', { name: 'Diagnostics ›' }).click()
  const drawer = page.getByRole('dialog', { name: 'Diagnostics' })
  const invariants = drawer.getByRole('table', { name: 'Invariants' })
  const journal = invariants.getByRole('row', { name: /journal append failures/ })
  for (const text of ['All trading', 'HALT', 'On target: 0']) await expect(journal).toContainText(text)
  await expect(invariants.getByRole('row', { name: /feed stale instruments/ })).toContainText('Critical: 2')
  await expect(invariants.getByRole('row', { name: /fill to protection p999/ })).toContainText('Not measured')
  await expect(drawer.getByRole('list', { name: 'Feed ages' })).toContainText('2,000 ms old')
  await expect(drawer.getByRole('list', { name: 'Feed ages' })).toContainText('no price yet')
  await expect(drawer.getByRole('region', { name: 'Latency per stage' })).toContainText('Nothing has been measured yet.')
  await expect(drawer).toContainText('Doctor has not run since Intellect started.')
  await expect(drawer).toContainText('Alert delivery and storage')
  await page.keyboard.press('Escape')
  await expect(drawer).toBeHidden()
})
