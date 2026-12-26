// REQ-UI-055 on the engine's own answers (REQ-UI-057): each card shows what the engine said, or "—"
// with the engine's reason. Nothing here is worked out by the page.
import { readFileSync } from 'node:fs'
import { expect, type Locator, type Page } from '@playwright/test'
import { signIn } from './helpers'
import { test } from './replay/engine'

type Engine = Parameters<Parameters<typeof test>[2]>[0]['engine']
type Options = Parameters<Engine['play']>[1]

const openPage = async (page: Page): Promise<void> => {
  await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: 'Options' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Options Intelligence' })).toBeVisible()
}
const show = async (page: Page, engine: Engine, state: string, options?: Options): Promise<void> => {
  await engine.play(`sample-day-${state}`, options)
  await signIn(page)
  await openPage(page)
}
const card = (page: Page, title: string): Locator => page.getByRole('heading', { level: 2, name: title, exact: true }).locator('xpath=ancestor::section[1]')

interface Exchange { readonly line: { readonly op: string }; answer: unknown }
type Fields = Record<string, unknown>
/** A recording of the engine with one answer changed, for a state that the sample day does not reach. */
function changed(state: string, op: string, change: (answer: Fields) => void): object {
  const recording = JSON.parse(readFileSync(new URL(`./fixtures/sample-day-${state}.json`, import.meta.url), 'utf8')) as { exchanges: Exchange[] }
  for (const one of recording.exchanges) if (one.line.op === op) change(one.answer as Fields)
  return recording
}
const showChanged = async (page: Page, engine: Engine, recording: object): Promise<void> => {
  await engine.play(recording)
  await signIn(page)
  await openPage(page)
  await expect(strip(page)).toBeVisible()
}
const strip = (page: Page): Locator => page.getByRole('region', { name: "Today's signal" })

test.describe('the Options page in the afternoon of the sample day', () => {
  test.beforeEach(async ({ page, engine }) => {
    await show(page, engine, 'afternoon')
    await expect(strip(page)).toBeVisible()
  })

  test('says which instrument, which expiry, the time of the figures, and that they are invented', async ({ page }) => {
    await expect(page.getByRole('note').filter({ hasText: 'SYNTHETIC' }).first()).toBeVisible()
    await expect(page.getByText('SPX · expiry 2027-03-10 · updated 12:59:32 ET')).toBeVisible()
    await expect(page.getByText('Price feed: LIVE')).toBeVisible()
    await expect(page.getByRole('group', { name: 'Instrument' }).getByRole('button')).toHaveText(['SPX'])
    // The wide panels scroll out of sight of the head, so each carries the mark itself.
    for (const title of ['Veera Moxy aggregate', 'Option data quality']) await expect(card(page, title).locator('header').first()).toContainText('SYNTHETIC')
  })

  test("shows today's signal as the vote of the indicators that can lean", async ({ page }) => {
    await expect(strip(page)).toContainText('NEUTRAL')
    await expect(strip(page)).toContainText('The indicators give no clear direction.')
    await expect(strip(page)).toContainText('3 indicators voted')
    await expect(strip(page)).toContainText('1 up · 1 neither · 1 down')
    const split = strip(page).getByRole('img', { name: '1 lean up, 1 lean down, 1 neither' })
    expect(await split.locator('span').evaluateAll((parts) => parts.map((p) => p.getAttribute('data-tone')))).toEqual(['up', 'flat', 'down'])
  })

  test('shows the IV regime, with no rank and the reason why', async ({ page }) => {
    const iv = card(page, 'IV regime')
    for (const text of ['Call IV15.5%', 'Put IV15.5%', 'HV 20D10.7%', 'IV / RV1.45×', 'Spread$0.30', 'Gamma0.0358', 'Theta /day, per share−7.42', 'Vega0.444', 'IV rank: —', 'Options are expensive', 'Option prices expect bigger moves than the market has made lately.', '↘ FAVORS SELLERS']) await expect(iv).toContainText(text)
    await expect(iv).toContainText('IV rank: This needs the implied volatility of 252 earlier sessions, and none is stored yet.')
    await expect(iv.getByText(/BULL|BEAR/)).toHaveCount(0)
  })

  test('shows the expected move to the close in dollars and percent, with the prior close', async ({ page }) => {
    const move = card(page, 'Expected move')
    for (const text of ['Expected move to the close±$17.30', '0.29%', '2027-03-10 · 0DTE', '6,006.14 now', 'Prior close 5,990.37', '↗ BULL']) await expect(move).toContainText(text)
    // 5,990.37 stands near the low end of 5,988.84 to 6,023.44.
    expect(await move.getByTitle('The prior close', { exact: true }).evaluate((mark) => mark.style.getPropertyValue('--at'))).toBe('4.4%')
    await expect(move.getByRole('img', { name: 'Spot 6,006.14 in the middle of the expected range 5,988.84 to 6,023.44; the prior close was 5,990.37' })).toBeVisible()
  })

  test('shows the put/call ratio as unknown, never as zero, with the reason', async ({ page }) => {
    const flow = card(page, 'Put / call ratio')
    await expect(flow).toContainText('P/C premium ratio—')
    await expect(flow).toContainText('Call prem—')
    await expect(flow).toContainText('The volume of today is missing for 4 of 4 options.')
    await expect(flow).toContainText('NO LEAN')
    await expect(flow.getByText(/0\.00|\$0/)).toHaveCount(0)
  })

  test('shows gamma exposure with its walls, as a regime and not a direction', async ({ page }) => {
    const gamma = card(page, 'Gamma exposure')
    for (const text of ['−3,886.546', 'Call wall6,015', 'Put wall6,000', 'TRENDING']) await expect(gamma).toContainText(text)
    await expect(gamma.getByRole('list', { name: 'Top call strikes by gamma exposure' }).getByRole('listitem')).toHaveCount(5)
    await expect(gamma.getByText(/BULL|BEAR/)).toHaveCount(0)
    await expect(gamma.getByText('⚡ TRENDING')).toHaveAttribute('title', /says nothing about direction/)
  })

  test('shows the strike zones with max pain', async ({ page }) => {
    const zones = card(page, 'Strike zones')
    for (const text of ['Max pain6,000', '6,010Γ 0.0322', '6,005Γ 0.0358', 'spot 6,006', 'NEUTRAL']) await expect(zones).toContainText(text)
    await expect(zones.getByRole('region', { name: 'Resistance (call gamma walls)' }).getByRole('listitem')).toHaveText(['6,010Γ 0.0322', '6,015Γ 0.0215', '6,020Γ 0.0127'])
    await expect(zones.getByRole('region', { name: 'Support (put gamma walls)' }).getByRole('listitem')).toHaveText(['6,005Γ 0.0358', '6,000Γ 0.0277', '5,995Γ 0.0171'])
  })

  test('draws the Moxy of the calls and of the puts apart, and what they say together', async ({ page }) => {
    const moxy = card(page, 'Veera Moxy aggregate')
    await expect(moxy.locator('header').first()).toContainText('↘ BEAR')
    const calls = page.getByRole('article', { name: 'Calls Δ10–70' })
    for (const text of ['4 strikes', 'MOM: BEAR', 'ACCEL: UP', 'ZERO: BELOW']) await expect(calls).toContainText(text)
    const puts = page.getByRole('article', { name: 'Puts Δ10–70' })
    for (const text of ['5 strikes', 'MOM: BULL', 'ACCEL: DOWN', 'ZERO: BELOW']) await expect(puts).toContainText(text)
    await expect(calls.getByRole('img', { name: /Moxy, summed/ })).toBeVisible()
    await expect(calls).toContainText('These options are losing value: the blue line is below the yellow line.')
    await expect(moxy.getByText('↘ BEAR')).toHaveAttribute('title', /Calls rising and puts falling leans up/)
    await expect(page.getByRole('list', { name: 'What the two sides say together' }).locator('[data-now="true"]')).toContainText('CALLS ↓ + PUTS ↑')
  })

  test('shows the history behind it, with its source and what is never topped up', async ({ page }) => {
    const quality = card(page, 'Option data quality')
    await expect(quality.getByRole('img', { name: '100% of the fillable contracts are complete, 22 of 22' })).toBeVisible()
    for (const text of ['VOG gate', 'at least 200 bars', 'at least 35 bars', '10-session history', 'Invented sample data', '— (invented data is not topped up)']) await expect(quality).toContainText(text)
    await expect(quality.getByRole('list', { name: 'Readiness by use' }).getByRole('listitem')).toHaveCount(3)
    await expect(quality.getByRole('status')).toContainText('The history of SPX is enough')
  })

  test('has no order control', async ({ page }) => {
    // Everything below the page's header, whose buttons only open other pages.
    const figures = page.getByRole('main').locator('header + div')
    await expect(figures.getByRole('button')).toHaveText(['SPX'])
    await expect(figures.getByRole('textbox')).toHaveCount(0)
  })
})

test('before the open the Moxy warms up and too few indicators have a value', async ({ page, engine }) => {
  await show(page, engine, 'before-the-open')
  await expect(strip(page)).toContainText('Not enough to say')
  await expect(strip(page).locator('b').filter({ hasText: 'NEUTRAL' })).toHaveAttribute('data-tone', 'muted')
  await expect(page.getByRole('article', { name: 'Calls Δ10–70' })).toContainText('— Not enough data yet today: 0 of the 35 two-minute bars needed.')
  await expect(card(page, 'Veera Moxy aggregate')).toContainText('NO LEAN')
})

test('after the close every figure of the chain is unknown with its reason, and the feed is down', async ({ page, engine }) => {
  await show(page, engine, 'over')
  await expect(page.getByText('SPX · no expiry today · updated 16:02:30 ET')).toBeVisible()
  await expect(page.getByText('Price feed: DOWN')).toBeVisible()
  await expect(page.getByRole('status').filter({ hasText: 'No SPX options that expire today are loaded, so most cards are empty.' })).toBeVisible()
  const reason = 'The calls and the puts that expire in this session are not both loaded.'
  for (const title of ['IV regime', 'Expected move', 'Put / call ratio', 'Gamma exposure', 'Strike zones']) await expect(card(page, title)).toContainText(reason)
  await expect(card(page, 'IV regime')).toContainText('HV 20D')
  await expect(card(page, 'Gamma exposure')).toContainText('Call wall—')
  await expect(card(page, 'Option data quality')).toContainText('No SPX options are loaded right now, so there is no history to check.')
  await expect(page.getByText('SYNTHETIC').first()).toBeVisible()
})

test('a failed refresh keeps the last figures and marks them STALE with their age', async ({ page, engine }) => {
  let lost = false
  await show(page, engine, 'afternoon', { before: (command) => (lost && command === 'market_intelligence' ? Promise.reject(new Error('the link is gone')) : undefined) })
  await expect(strip(page)).toBeVisible()
  lost = true
  await expect(page.getByText('Figures STALE')).toBeVisible()
  await expect(page.getByRole('status').filter({ hasText: 'These figures are' })).toContainText(/^Intellect gave no answer that this page can read\. These figures are \d+ seconds old\.$/)
  await expect(card(page, 'IV regime')).toContainText('15.5%')
  await expect(page.getByText('Price feed: LIVE')).toBeVisible()
  lost = false
  await expect(page.getByText('Figures STALE')).toHaveCount(0)
})

test('a history that is not answered any more is marked old in its panel', async ({ page, engine }) => {
  test.setTimeout(60_000)
  let lost = false
  await show(page, engine, 'afternoon', { before: (command) => (lost && command === 'market_history_readiness' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(card(page, 'Option data quality')).toContainText('The history of SPX is enough')
  lost = true
  await expect(card(page, 'Option data quality').getByRole('status').filter({ hasText: 'These figures are' })).toContainText(/\d+ seconds old\./, { timeout: 20_000 })
  await expect(card(page, 'Option data quality')).toContainText('22/22')
})

test('after a hidden while the price feed is not called live until the engine sends the price again', async ({ page, engine }) => {
  let silent = false
  await show(page, engine, 'afternoon', { before: (command) => (silent && command === 'subscribe' ? new Promise<void>(() => undefined) : undefined) })
  await expect(page.getByText('Price feed: LIVE')).toBeVisible()
  silent = true
  for (const state of ['hidden', 'visible']) {
    await page.evaluate((s) => {
      Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => s })
      document.dispatchEvent(new Event('visibilitychange'))
    }, state)
  }
  await expect(page.getByText('Price feed: waiting')).toBeVisible()
  await expect(page.getByText('Price feed: LIVE')).toHaveCount(0)
})

test('a price that was never answered is said by name, and the figures are not called old for it', async ({ page, engine }) => {
  await show(page, engine, 'afternoon', { before: (command) => (command === 'subscribe' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(page.getByText('Price feed: not answered')).toBeVisible()
  await expect(card(page, 'IV regime')).toContainText('15.5%')
  await expect(page.getByText('Figures STALE')).toHaveCount(0)
})

test('a known put/call ratio stands with its premiums, each under its own name', async ({ page, engine }) => {
  await showChanged(page, engine, changed('afternoon', 'market.intelligence', (answer) => {
    answer.put_call = { value: { ratio: '0.62', call_premium: '1250000.00', put_premium: '775000.00', call_share: '0.62', lean: 'BULL' } }
  }))
  const flow = card(page, 'Put / call ratio')
  for (const text of ['P/C premium ratio0.62', 'Call prem$1,250,000', 'Put prem$775,000', 'CALLS 62% of the premium', 'More money went into calls than into puts today.', '↗ BULL']) await expect(flow).toContainText(text)
})

test('a history that holds back new entries says so and names what is not complete or quiet', async ({ page, engine }) => {
  await showChanged(page, engine, changed('afternoon', 'market.history_readiness', (answer) => {
    const behind = { entries_open: false, ready_pct: '0.95', complete: 21, gapped: ['SPXW 5970 C'], oldest_incomplete: 'SPXW 5970 C', quiet: [{ contract_id: 'SPXW 5975 P', from: '2027-03-10T10:00:00-06:00', to: '2027-03-10T10:20:00-06:00' }] }
    answer.instruments = (answer.instruments as Fields[]).map((one) => (one.symbol === 'SPX' ? { ...one, ...behind } : one))
  }))
  const quality = card(page, 'Option data quality')
  await expect(quality).toContainText('New entries on SPX wait until 100% of the contracts are complete. 21 of 22 are now.')
  await expect(quality).not.toContainText('does not hold back')
  await quality.getByText('Not complete or quiet, by name (2)').click()
  await expect(quality.getByRole('listitem').filter({ hasText: 'SPXW 5970 C' })).toContainText('gapped')
  await expect(quality.getByRole('listitem').filter({ hasText: 'SPXW 5975 P' })).toContainText(/Quiet from \d\d:\d\d.* to \d\d:\d\d/)
})

test('strikes that are left out of the Moxy are counted beside those that are read', async ({ page, engine }) => {
  await showChanged(page, engine, changed('afternoon', 'market.intelligence', (answer) => {
    const moxy = answer.moxy as { calls: { value: Fields } }
    moxy.calls.value.left_out = 2
  }))
  await expect(page.getByRole('article', { name: 'Calls Δ10–70' })).toContainText('4 strikes · 2 left out')
})

test('with no price at all the page says that there is nothing to work out', async ({ page, engine }) => {
  await showChanged(page, engine, changed('afternoon', 'market.intelligence', (answer) => { answer.spot = null }))
  await expect(page.getByRole('status').filter({ hasText: 'No prices of SPX have arrived yet, so there is nothing to work out.' })).toBeVisible()
})

test('a page that was never answered says so and shows no figure', async ({ page, engine }) => {
  await show(page, engine, 'afternoon', { before: (command) => (command === 'market_intelligence' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(page.getByRole('alert')).toContainText('Data unavailable')
  await expect(page.getByRole('alert')).toContainText('Nothing on this page is current')
  await expect(strip(page)).toHaveCount(0)
})

test('shows no figure while nobody knows where the figures come from', async ({ page, engine }) => {
  await show(page, engine, 'afternoon', { before: (command) => (command === 'market_history_readiness' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(page.getByRole('alert')).toContainText('Data unavailable')
  await expect(strip(page)).toHaveCount(0)
  await expect(page.getByText('15.5%')).toHaveCount(0)
})

test('in a plain browser the page says that it needs the app', async ({ page }) => {
  await signIn(page)
  await openPage(page)
  await expect(page.getByRole('status').filter({ hasText: 'needs the Intellect app' })).toBeVisible()
  await expect(page.getByRole('main')).not.toContainText('NEUTRAL')
})

test('is reached by the old Options Intelligence address', async ({ page }) => {
  await signIn(page)
  await page.goto('/#options-intelligence')
  await expect(page.getByRole('heading', { level: 1, name: 'Options Intelligence' })).toBeVisible()
})
