// What the upper half of Manual does at its edges (the second review of M1-79): keys behind an open
// layer, figures that are old, answers that do not fit what was asked, what the old sample data may
// not say inside the app, and each part of the chain read in its own place.
import { expect, type Locator, type Page } from '@playwright/test'
import { changeStub, readApi, stubApi } from './helpers'
import { test } from './replay/engine'
import { chain, changed, chart, large, open, recordingOf, strikeRow, tabs, ticket, type Exchange, type Recording } from './manualPage'

type Fields = Record<string, unknown>
const CALL = 'SPXW:SPX:20270310:5990:C'
const PUT = 'SPXW:SPX:20270310:5990:P'
const WRONG = 'The answer of Intellect did not fit what was asked.'
const visibility = (page: Page, state: 'hidden' | 'visible') => page.evaluate((s) => {
  Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => s })
  document.dispatchEvent(new Event('visibilitychange'))
}, state)

test.describe('no key reaches an order or changes the contract behind an open layer', () => {
  const LAYERS: readonly (readonly [string, (page: Page) => Promise<unknown>, string])[] = [
    ['the large chart', (page) => page.getByTitle("Open this contract's chart, large").click(), 'Strike chart'],
    ['the question whether to cancel every order', (page) => page.keyboard.press('Shift+X'), 'Cancel every working order?'],
    ['the list of keys', (page) => page.keyboard.press('Shift+?'), 'Keyboard shortcuts'],
  ]
  for (const [name, show, title] of LAYERS) {
    test(name, async ({ page, engine }) => {
      await open(page, engine)
      await expect(chain(page).getByRole('grid')).toBeVisible()
      // Read by its text: the page behind an open layer has no roles.
      const working = page.locator('h2', { hasText: 'Working orders · SPX' })
      await expect(working).toHaveText('Working orders · SPX (2)')
      await show(page)
      const layer = page.getByRole('dialog', { name: title })
      await expect(layer).toBeVisible()
      const contract = await ticket(page).getByLabel('Loaded contract').locator('strong').innerText()
      await layer.getByRole('heading').first().click()
      // The order first, with the time an armed order takes to be checked, so Enter would send it.
      await page.keyboard.press('b')
      await page.waitForTimeout(1000)
      for (const key of ['Enter', 'p', '1', 'ArrowDown', 'ArrowRight', 'x', 'Shift+X', 'Shift+F']) await page.keyboard.press(key)
      // Longer than the strip waits between two readings, so an order sent by a key would show.
      await page.waitForTimeout(3000)
      await expect(working).toHaveText('Working orders · SPX (2)')
      await expect(page.locator('dialog[open]')).toHaveCount(1)
      await expect(ticket(page).getByLabel('Loaded contract').locator('strong')).toHaveText(contract)
      await expect(ticket(page)).not.toContainText('ARMED')
    })
  }
})

test('the price above the large chart is marked old when the chain is not answered any more', async ({ page, engine }) => {
  let lost = false
  await open(page, engine, undefined, { before: (command) => (lost && command === 'market_chain' ? Promise.reject(new Error('gone')) : undefined) })
  await chain(page).getByRole('button', { name: 'Open the chart of SPX 5990 Call' }).click()
  await expect(large(page)).toContainText('B 18.40')
  lost = true
  await expect(large(page).getByRole('status').filter({ hasText: /These figures are \d+ seconds old\./ })).toBeVisible()
})

test('the large chart says that the chain is being read, and then that it could not be loaded', async ({ page, engine }) => {
  let fail: () => void = () => undefined
  const held = new Promise<void>((_, reject) => { fail = () => { reject(new Error('gone')) } })
  await open(page, engine, undefined, { before: (command) => (command === 'market_chain' ? held : undefined) })
  await page.getByTitle("Open this contract's chart, large").click()
  await expect(large(page).getByRole('status')).toHaveText('Reading the option chain…')
  fail()
  await expect(large(page).getByRole('status')).toContainText('The chain could not be loaded.')
})

test('inside the app the old sample data says nothing about where the prices of this page come from', async ({ page, engine }) => {
  await open(page, engine)
  await expect(chain(page).getByRole('grid')).toBeVisible()
  await expect(ticket(page)).toContainText('The prices in this ticket are old sample prices, not the ones in the option chain. The ticket moves to the engine in a later step.')
  await expect(ticket(page).getByLabel('Loaded contract')).not.toContainText(/LIVE|OLD/)
  await expect(ticket(page).getByLabel('Loaded contract')).toContainText(/\d{4}[CP]\s*Δ -?0\.\d\d · IV /)
  await expect(page.getByText(/Manual feed/)).toHaveCount(0)
  await expect(page.getByText('DATA', { exact: true })).toHaveCount(0)
  await expect(page.getByText(/= prices|supplies prices/)).toHaveCount(0)
  await expect(page.getByText('IBKR takes the orders')).toBeVisible()
})

test('a failed update of the old sample data says that the ticket, orders and positions are not up to date', async ({ page, engine }) => {
  await stubApi(page, { '/api/manual': 'passthrough' })
  await open(page, engine)
  await expect(chain(page).getByRole('grid')).toBeVisible()
  await changeStub(page, '/api/manual', { status: 500, json: {} })
  await expect(page.getByText('The ticket, orders and positions below are not up to date.')).toBeVisible()
})

test('after a hidden while the price is not called live until the engine sends it again', async ({ page, engine }) => {
  let silent = false
  await open(page, engine, undefined, { before: (command) => (silent && command === 'subscribe' ? new Promise<void>(() => undefined) : undefined) })
  const spx = tabs(page).getByRole('tab', { name: /SPX/ })
  await expect(spx.getByRole('img', { name: 'Feed Live' })).toBeVisible()
  silent = true
  await visibility(page, 'hidden')
  await visibility(page, 'visible')
  await expect(spx.getByRole('img', { name: 'Waiting for the price…' })).toBeVisible()
  await expect(spx.getByRole('img', { name: 'Feed Live' })).toHaveCount(0)
})

test('a fresh chain is not called old because the list of expiry days failed', async ({ page, engine }) => {
  test.setTimeout(90_000)
  let lost = false
  await page.clock.install()
  await open(page, engine, undefined, { before: (command) => (lost && command === 'market_expiries' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(chain(page).getByRole('grid')).toBeVisible()
  lost = true
  await page.clock.fastForward(31_000)
  await expect(chain(page).getByText(/^LIVE · /)).toBeVisible()
  await expect(chain(page)).not.toContainText('seconds old')
  await expect(chain(page)).not.toContainText('The list of expiry days')
  await page.clock.fastForward(61_000)
  await expect(chain(page)).toContainText('The list of expiry days could not be read again.')
  await expect(chain(page).getByRole('grid')).toBeVisible()
})

test('while the chain is old the head says STALE alone and one sentence gives the age', async ({ page, engine }) => {
  let lost = false
  await open(page, engine, undefined, { before: (command) => (lost && command === 'market_chain' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(chain(page).getByText(/^LIVE · Greeks \d+s old$/)).toBeVisible()
  lost = true
  await expect(chain(page).getByText('STALE', { exact: true })).toBeVisible()
  await expect(chain(page)).not.toContainText(/Greeks/)
})

test('after the close the page says that no options are loaded, not that there never was a history', async ({ page, engine }) => {
  await open(page, engine, 'sample-day-over')
  await expect(page.getByRole('status').filter({ hasText: 'No SPX options are loaded right now. New SPX entries wait for them.' })).toBeVisible()
  await expect(page.getByText('No option history yet')).toHaveCount(0)
})

const UNFIT: readonly (readonly [string, string, Fields])[] = [
  ['bars of another instrument', 'market.bars', { symbol: 'SPY' }],
  ['bars of another time frame', 'market.bars', { tf: '15m' }],
  ['chain of another instrument', 'market.chain', { symbol: 'QQQ' }],
  ['chain of another expiry', 'market.chain', { expiry: '20270311' }],
  ['expiry days of another instrument', 'market.expiries', { symbol: 'QQQ' }],
]
for (const [name, op, wrong] of UNFIT) {
  test(`draws no ${name} than was asked for, and says that the answer did not fit`, async ({ page, engine }) => {
    await open(page, engine, changed(op, (answer) => { Object.assign(answer, wrong) }))
    const panel = op === 'market.bars' ? chart(page) : chain(page)
    await expect(panel).toContainText(WRONG)
    await expect(panel.getByRole(op === 'market.bars' ? 'img' : 'grid', op === 'market.bars' ? { name: /^Candles/ } : {})).toHaveCount(0)
  })
}

test('takes the first of the expiry days', async ({ page, engine }) => {
  await open(page, engine, changed('market.expiries', (answer, request) => { if (request.symbol === 'SPX') answer.expiries = ['20270310', '20270317'] }))
  await expect(chain(page)).toContainText('Expiry 2027-03-10')
})

test('counts the age of the Greeks on while no newer chain has come', async ({ page, engine }) => {
  let held = false
  await open(page, engine, undefined, { before: (command) => (held && command === 'market_chain' ? new Promise<void>(() => undefined) : undefined) })
  await expect(chain(page).getByText('LIVE · Greeks 34s old')).toBeVisible()
  held = true
  await expect(chain(page).getByText(/^LIVE · Greeks (3[7-9])s old$/)).toBeVisible()
})

test('writes the IV of the calls and of the puts each in its own place', async ({ page, engine }) => {
  await open(page, engine, changed('market.chain', (answer) => {
    for (const s of answer.strikes as { put: Fields }[]) s.put.iv = '0.1810'
  }))
  await expect(chain(page)).toContainText('ATM IV C 15.5% · P 18.1%')
})

test('brings the at-the-money strike back into view with Re-centre', async ({ page, engine }) => {
  await open(page, engine, changed('market.chain', (answer) => {
    const strikes = answer.strikes as Fields[]
    const far = Array.from({ length: 30 }, (_, i) => ({ strike: `${String(6025 + i * 5)}.00`, call: null, put: null }))
    answer.strikes = [...strikes, ...far]
  }))
  const list = chain(page).getByRole('grid')
  await expect(strikeRow(page, 6005)).toBeInViewport()
  await list.evaluate((node) => { node.scrollTop = node.scrollHeight })
  await expect(strikeRow(page, 6005)).not.toBeInViewport()
  await chain(page).getByRole('button', { name: 'Re-centre' }).click()
  await expect(strikeRow(page, 6005)).toBeInViewport()
})

test('marks the position and the working order of a contract on its own side of its own strike', async ({ page, engine }) => {
  await stubApi(page, { '/api/positions': 'passthrough' })
  await open(page, engine)
  await expect(chain(page).getByRole('grid')).toBeVisible()
  type Row = Fields & { symbol: string }
  const wire = await readApi<{ positions: Row[]; orders: Row[] }>(page, '/api/positions')
  const [position, order] = [wire.positions.find((p) => p.symbol === 'SPX'), wire.orders.find((o) => o.symbol === 'SPX')]
  if (!position || !order) throw new Error('the sample data has no SPX position and order')
  await changeStub(page, '/api/positions', { json: { ...wire, positions: [{ ...position, contract_id: CALL, qty: 3 }], orders: [{ ...order, contract_id: PUT }] } })
  await expect(strikeRow(page, 5990).locator('[data-right="C"]').getByTitle('3 held')).toBeVisible()
  await expect(strikeRow(page, 5990).locator('[data-right="P"]').getByTitle('1 working')).toBeVisible()
  await expect(chain(page).getByTitle(/held|working/)).toHaveCount(2)
})

test('draws the spot line between the two strikes that the price lies between', async ({ page, engine }) => {
  await open(page, engine)
  await expect(chain(page).getByTestId('spot-line')).toBeVisible()
  const around = await chain(page).getByTestId('spot-line').evaluate((line) => [
    line.parentElement?.previousElementSibling?.querySelector('[data-strike]')?.getAttribute('data-strike'),
    line.nextElementSibling?.getAttribute('data-strike'),
  ])
  expect(around).toEqual(['6005', '6010'])
})

/** The recording knows the bars of the call alone: the put's are the same ones under its own name, fewer. */
function withPutBars(): Recording {
  const recording = recordingOf('afternoon')
  const puts: Exchange[] = []
  for (const one of recording.exchanges) {
    if (one.line.op !== 'market.bars' || one.line.request.contract_id !== CALL) continue
    const cut = Object.fromEntries(Object.entries(one.answer).map(([key, value]) => [key, Array.isArray(value) ? value.slice(0, 60) : value]))
    puts.push({ ...one, line: { ...one.line, request: { ...one.line.request, contract_id: PUT } }, answer: { ...cut, contract_id: PUT } })
  }
  recording.exchanges.push(...puts)
  return recording
}

test('the chart button of a put opens the chart of the put', async ({ page, engine }) => {
  await open(page, engine, withPutBars())
  await chain(page).getByRole('button', { name: 'Open the chart of SPX 5990 Put' }).click()
  for (const text of ['SPX 5990 Put', 'B 2.45', 'A 2.65']) await expect(large(page)).toContainText(text)
  await expect(large(page).getByRole('img', { name: 'Candles, 60 bars' })).toBeVisible()
})

test('shows the Moxy, the delta, the bid and the ask of each side on that side', async ({ page, engine }) => {
  await open(page, engine)
  const call = strikeRow(page, 5990).locator('[data-right="C"]')
  const put = strikeRow(page, 5990).locator('[data-right="P"]')
  await expect(call.getByRole('img')).toHaveAccessibleName('Moxy bearish')
  await expect(put.getByRole('img')).toHaveAccessibleName('Moxy bullish')
  const read = (side: typeof call) => side.getByRole('button').evaluateAll((all) => all.slice(0, 3).map((b) => b.textContent))
  expect(await read(call)).toEqual(['0.88', '18.40', '18.90'])
  expect(await read(put)).toEqual(['2.45', '2.65', '−0.12'])
})

test('a click on a bid chooses the bid in the ticket, and on an ask the ask', async ({ page, engine }) => {
  await open(page, engine)
  const chosen = ticket(page).getByRole('button', { name: /(Bid|Ask)$/, pressed: true })
  await strikeRow(page, 5990).getByRole('button', { name: 'Call 5990, bid 18.40: load it' }).click()
  await expect(chosen).toHaveAccessibleName(/Bid$/)
  await strikeRow(page, 5990).getByRole('button', { name: 'Call 5990, ask 18.90: load it' }).click()
  await expect(chosen).toHaveAccessibleName(/Ask$/)
})

test('old bars are marked old under their chart', async ({ page, engine }) => {
  let lost = false
  await open(page, engine, undefined, { before: (command) => (lost && command === 'market_bars' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(chart(page).getByRole('img', { name: 'Candles, 209 bars' })).toBeVisible()
  lost = true
  await expect(chart(page).getByRole('status')).toContainText(/These figures are \d+ seconds old\./)
  await expect(chart(page).getByRole('img', { name: 'Candles, 209 bars' })).toBeVisible()
})

test('shows no VIX while nobody knows where the figures come from', async ({ page, engine }) => {
  await open(page, engine, undefined, { before: (command) => (command === 'market_history_readiness' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(chain(page).getByRole('alert')).toBeVisible()
  // Time for the context to be answered: before that there is no VIX to hide.
  await page.waitForTimeout(3000)
  await expect(page.getByRole('img', { name: 'No VIX reading' })).toContainText('—')
})

/** Where an element begins and ends, from the top of the window. */
async function span(part: Locator): Promise<{ readonly top: number; readonly bottom: number }> {
  const box = await part.boundingBox()
  if (!box) throw new Error('not on the page')
  return { top: box.y, bottom: box.y + box.height }
}

test('writes the source in the row of the time frames, and leaves the Moxy of the chart whole', async ({ page, engine }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await open(page, engine)
  const source = await span(chart(page).getByText('Source: invented sample data.'))
  const frames = await span(chart(page).getByRole('group', { name: 'Timeframe' }))
  expect(Math.abs((source.top + source.bottom - frames.top - frames.bottom) / 2)).toBeLessThan(6)
  // With the sample data's P/L the brokers row takes two lines; only then does the chart stand where it stays.
  await expect(page.getByText('Net P/L').locator('..').locator('strong')).toContainText('$')
  expect((await span(chart(page).getByText('MOM: '))).bottom).toBeLessThanOrEqual((await span(chart(page))).bottom)
})

test('marks the VIX as not current when its own answer is not renewed, though its price is', async ({ page, engine }) => {
  let lost = false
  await open(page, engine, undefined, { before: (command) => (lost && command === 'market_context' ? Promise.reject(new Error('gone')) : undefined) })
  await expect(page.getByRole('img', { name: 'VIX 15.51: between 15 and 20' })).toBeVisible()
  lost = true
  await expect(page.getByRole('img', { name: 'VIX 15.51: between 15 and 20. This price is not current.' })).toBeVisible()
})

test('says beside the time zone which bars are stored history', async ({ page, engine }) => {
  await open(page, engine, 'sample-day-before-the-open')
  await expect(chart(page).getByText(/^Times in America\/Chicago \(C[SD]T\) · Shaded bars are stored history; the others were seen live\.$/)).toBeVisible()
})
