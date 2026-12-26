import { expect, test, type Locator, type Page } from '@playwright/test'
import { changeStub, readApi, signIn, stubApi } from './helpers'
const open = async (page: Page): Promise<void> => { await page.goto('/#manual-orders'); await expect(page.getByRole('heading', { level: 1, name: /Manual Orders/ })).toBeVisible(); await expect(buy(page)).toBeVisible() }
const buy = (page: Page) => page.getByRole('button', { name: /^(REAL ORDER · )?(BUY \d|Blocked|Checking|Choose a contract|Complete the ticket)/ })
const ticket = (page: Page) => page.getByRole('heading', { level: 2, name: 'Order ticket' }).locator('xpath=../..')
const confirm = (page: Page) => page.getByRole('dialog', { name: /Confirm BUY/ })
const ready = async (page: Page): Promise<void> => { await expect(buy(page)).toHaveText(/^BUY \d+ SPX \d+[CP] @/, { timeout: 8000 }) }
interface Side { bid: number; ask: number; mid: number; tick: number }
/**
 * A frozen page beside a mock engine that goes on quoting would be two markets. This gives every pre-flight answer the bid of
 * the snapshot on screen, as the one engine behind both does.
 */
async function quoteAsShown(page: Page): Promise<void> {
  await page.evaluate(() => {
    interface Shown { __stubs: Record<string, { json: { chain: { rows: Record<'call' | 'put', { contract_id: string; bid: number }>[] } } }>; fetch: typeof window.fetch }
    const w = window as unknown as Shown
    const inner = w.fetch
    const value: typeof window.fetch = async (input, init) => {
      const reply = await inner(input, init)
      if (input !== '/api/orders/preflight' || !reply.ok) return reply
      const body = await reply.json() as { quote: { bid: number } }
      const id = (JSON.parse(init?.body as string) as { contract_id: string }).contract_id
      const side = w.__stubs['/api/manual']?.json.chain.rows.flatMap((r) => [r.call, r.put]).find((s) => s.contract_id === id)
      return new Response(JSON.stringify({ ...body, quote: { ...body.quote, bid: side?.bid } }), { status: reply.status })
    }
    Object.defineProperty(w, 'fetch', { configurable: true, value })
  })
}
interface Priced extends Side { entry_prices: { price: number }[] }
interface Wire { chain: { rows: { call: Priced; put: Priced }[] } }
/** The same snapshot with every price `ticks` ticks higher, the offered entry prices included, as a live market moves them. */
const raised = (wire: Wire, ticks: number): Wire => {
  const up = (side: Priced): Priced => {
    const by = (price: number): number => Number((price + side.tick * ticks).toFixed(2))
    return { ...side, bid: by(side.bid), ask: by(side.ask), mid: by(side.mid), entry_prices: side.entry_prices.map((e) => ({ ...e, price: by(e.price) })) }
  }
  return { ...wire, chain: { ...wire.chain, rows: wire.chain.rows.map((r) => ({ ...r, call: up(r.call), put: up(r.put) })) } }
}
/**
 * Opens the page on a frozen snapshot, with a way to move its prices and wait until the ticket shows the new ask. A test that
 * sends an order starts here: at a price that moves by itself the page can rightly refuse, and the owner would press again.
 */
async function openFrozen(page: Page) {
  await stubApi(page, { '/api/manual': 'passthrough' })
  await signIn(page)
  const wire = await readApi<Wire>(page, '/api/manual')
  await changeStub(page, '/api/manual', { json: wire })
  await quoteAsShown(page)
  await open(page)
  await ready(page)
  const askButton = page.getByRole('group', { name: 'Entry price' }).locator('button[title="Ask"]')
  const ask = async (): Promise<string> => /^[\d.]+/.exec((await askButton.textContent()) ?? '')?.[0] ?? ''
  const before = await ask()
  const move = async (ticks: number): Promise<string> => {
    await changeStub(page, '/api/manual', { json: raised(wire, ticks) })
    await expect.poll(ask).not.toBe(before)
    const after = await ask()
    // The button names the new price only once it has been checked again, so by then the page has settled on it.
    await expect(buy(page)).toContainText(`@ ${after}`)
    return after
  }
  return { before, move }
}
test.describe('manual', () => {
  // The chart, the chain and the strike charts are the engine's: see manualMarket.spec.ts.
  test('shows the instruments, the ticket and the strip, says that the chart and the chain need the app, with no console errors', async ({ page }) => {
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    page.on('console', (msg) => { if (msg.type() === 'error') problems.push(msg.text()) })
    await signIn(page)
    await open(page)
    await expect(page.getByRole('tab')).toHaveText([/^SPX/, /^SPY/, /^QQQ/])
    await expect(page.getByRole('tab', { name: /^SPX/ })).toHaveAttribute('aria-selected', 'true')
    await expect(page.getByRole('heading', { level: 2, name: 'Order ticket' })).toBeVisible()
    await expect(page.getByRole('status').filter({ hasText: 'needs the Intellect app' })).toBeVisible()
    await expect(page.getByRole('table',{ name: 'Open positions on SPX' }).or(page.getByText('No open positions on SPX.'))).toBeVisible()
    await ready(page)
    await expect(page.getByText(/Spreads/).first()).toBeVisible()
    expect(problems).toEqual([])
  })
  test('never flickers while live prices move: the ticket changes its numbers and nothing else', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    const seen = await page.evaluate(() => new Promise<{ added: number; removed: number; labels: string[]; checking: number; detailsOpen: boolean[] }>((resolve) => {
      const root = [...document.querySelectorAll('h2')].find((h) => h.textContent === 'Order ticket')?.parentElement?.parentElement
      if (!root) throw new Error('no ticket')
      const log = { added: 0, removed: 0, labels: [] as string[], checking: 0, detailsOpen: [] as boolean[] }
      const observer = new MutationObserver((records) => { for (const r of records) { log.added += r.addedNodes.length; log.removed += r.removedNodes.length } })
      observer.observe(root, { subtree: true, childList: true })
      const details = root.querySelector('details')
      if (details) details.open = true
      const label = (): string => [...root.querySelectorAll('button')].find((b) => /^(BUY|Blocked|Checking|Complete|Choose)/.test(b.textContent))?.textContent ?? ''
      const timer = setInterval(() => { const l = label(); if (l.startsWith('Checking')) log.checking++; log.labels.push(l); log.detailsOpen.push(root.querySelector('details')?.open ?? false) }, 50)
      setTimeout(() => { clearInterval(timer); observer.disconnect(); resolve(log) }, 6000)
    }))
    expect(seen.checking).toBe(0)
    expect(seen.added + seen.removed).toBe(0)
    expect(seen.detailsOpen.every(Boolean)).toBe(true)
    expect(seen.labels.every((l) => l.startsWith('BUY '))).toBe(true)
  })
  test('shows the day beside the ticket: P&L, positions, orders and which broker does what, and no VIX or trend without the engine', async ({ page }) => {
    await signIn(page)
    await open(page)
    for (const label of ['Net P/L', 'Positions', 'Orders', 'Ticket capital']) await expect(page.getByText(label, { exact: true }).first()).toBeVisible()
    await expect(page.getByRole('img', { name: 'No VIX reading' })).toContainText('—')
    await expect(page.getByRole('img', { name: 'Intellect gives no trend here yet.' })).toContainText('—')
    await expect(page.getByText(/^Split: .* = prices → .* = orders$/)).toBeVisible()
    await expect(page.getByText('IBKR', { exact: true }).first()).toBeVisible()
    await expect(page.getByText('not set up').first()).toBeVisible()
  })
  test('lets the owner pick any connected broker for this order, starting at the order broker from Config', async ({ page }) => {
    await signIn(page)
    await open(page)
    const pick = page.getByLabel('Send this order to')
    await expect(pick).toHaveValue('ibkr')
    await expect(pick.locator('option')).toHaveCount(2)
    await expect(pick.locator('option').first()).toContainText('your order broker')
    await ready(page)
    await pick.selectOption('tastytrade')
    await expect(pick).toHaveValue('tastytrade')
    await ready(page)
    await pick.selectOption('ibkr')
    await expect(pick).toHaveValue('ibkr')
  })
  test('sets a common capital or quantity in one tap', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    await ticket(page).getByRole('group', { name: 'Capital presets' }).getByRole('button', { name: '10,000' }).click()
    await expect(ticket(page).getByRole('textbox', { name: 'Capital' })).toHaveValue('10000')
    const quantity = ticket(page).getByRole('group', { name: 'Quantity' })
    await quantity.getByRole('button', { name: '5', exact: true }).click()
    await expect(ticket(page).getByRole('textbox', { name: 'Quantity' })).toHaveValue('5')
    await expect(quantity.getByRole('button', { name: 'AUTO' })).toHaveAttribute('aria-pressed', 'false')
    await expect(ticket(page).getByText(/Per contract: \$/)).toBeVisible()
    await quantity.getByRole('button', { name: 'AUTO' }).click()
    await expect(quantity.getByRole('button', { name: 'AUTO' })).toHaveAttribute('aria-pressed', 'true')
  })
  test('prices the entry from the mid with V1\'s discounts, and the target by percent or by dollars', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    const entries = page.getByRole('group', { name: 'Entry price' })
    await expect(entries.getByRole('button', { name: /Mid −5%/ })).toBeVisible()
    await entries.getByRole('button', { name: /Mid −10%/ }).click()
    await expect(page.getByLabel('Bid, entry and target').getByText('Mid −10%')).toBeVisible()
    const percent = ticket(page).getByRole('textbox', { name: 'Target percent' })
    const dollarsBox = ticket(page).getByRole('textbox', { name: 'Target dollars' })
    await dollarsBox.fill('500')
    await expect(ticket(page).getByText(/would earn \$(5\d\d|6\d\d)/)).toBeVisible({ timeout: 8000 })
    await expect(percent).not.toHaveValue('25')
    await ticket(page).getByRole('button', { name: '10%', exact: true }).click()
    await expect(percent).toHaveValue('10')
  })
  test('offers quick limit sells at +10% and +25% on a position, asking first and saying the engine works out the price', async ({ page }) => {
    await signIn(page)
    await open(page)
    const positions = page.getByRole('table', { name: 'Open positions on SPX' })
    await positions.getByRole('button', { name: /percent above entry/ }).first().click()
    const dialog = page.getByRole('dialog', { name: /^Sell SPX .* at \+\d+%\?$/ })
    await expect(dialog).toContainText('puts it on the tick grid')
    await dialog.getByRole('button', { name: /^Sell at \+/ }).click()
    await expect(page.getByText(/Limit sell at \+\d+% for .*accepted by the engine/)).toBeVisible()
  })
  test('names the manual route, and says Dry Run covers automated entries only', async ({ page }) => {
    await signIn(page)
    await open(page)
    await expect(page.getByLabel('Send this order to').locator('option:checked')).toHaveText(/IBKR ••••\d{4} · PAPER \(your order broker\)/)
    await expect(page.getByText(/AUTO: Dry Run (ON|OFF)/)).toBeVisible()
    await expect(page.getByText('(automated entries only)')).toBeVisible()
    await expect(ticket(page).getByText(/Sends to/)).toContainText('IBKR')
  })
  test('the keys pick a delta, flip the side and move the strike, but not while typing', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    await page.keyboard.press('2')
    await expect(page.getByRole('button', { name: /^0\.20/ })).toHaveAttribute('aria-pressed', 'true')
    await page.keyboard.press('p')
    await expect(page.getByRole('button', { name: /^PUT/ })).toHaveAttribute('aria-pressed', 'true')
    const label = (await ticket(page).getByText(/^SPX \d+[CP]$/).first().textContent()) ?? ''
    await page.keyboard.press('ArrowDown')
    await expect(ticket(page).getByText(/^SPX \d+[CP]$/).first()).not.toHaveText(label)
    await ticket(page).getByRole('textbox', { name: 'Capital' }).click()
    await page.keyboard.press('c')
    await expect(page.getByRole('button', { name: /^PUT/ })).toHaveAttribute('aria-pressed', 'true')
  })
  test('lists every key in a legend that ? opens and Esc closes', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    await page.keyboard.press('?')
    const legend = page.getByRole('dialog', { name: 'Keyboard shortcuts' })
    await expect(legend).toBeVisible()
    await expect(legend.getByText('Exit the selected position (asks first)')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(legend).toBeHidden()
  })
  test('works out the quantity from the capital exactly, and shows the cost, the target and the most it can lose', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    await expect(ticket(page).getByText(/\d+ contracts? at \$[\d.,]+ · cost \$[\d.,]+/)).toBeVisible()
    await expect(ticket(page).getByText(/Sell at \$[\d.,]+ · would earn/)).toBeVisible()
    await expect(ticket(page).getByText(/most you can lose/)).toBeVisible()
  })
  test('names the first failing check on the button, and explains it', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    await ticket(page).getByRole('textbox', { name: 'Capital' }).fill('100')
    await expect(buy(page)).toHaveText('Blocked: Capital does not cover one contract', { timeout: 8000 })
    await expect(buy(page)).toBeDisabled()
    await expect(ticket(page).getByText(/One contract costs/)).toHaveCount(1)
  })
  test('refuses a ticket that is not complete, in words, before the engine is asked', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    await ticket(page).getByRole('textbox', { name: 'Capital' }).fill('abc')
    await expect(buy(page)).toHaveText('Complete the ticket')
    await expect(ticket(page).getByText(/Enter the capital for this ticket/)).toBeVisible()
    await ticket(page).getByRole('textbox', { name: 'Capital' }).fill('5000')
    await ticket(page).getByRole('group', { name: 'Quantity' }).getByRole('button', { name: '1', exact: true }).click()
    await ticket(page).getByRole('textbox', { name: 'Quantity' }).fill('0')
    await expect(ticket(page).getByText(/At least one contract/)).toBeVisible()
    await expect(buy(page)).toBeDisabled()
  })
  test('blocks a price far from the market and says why', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    await ticket(page).getByRole('textbox', { name: 'Custom entry price' }).fill('99')
    await expect(buy(page)).toHaveText('Blocked: Price too far from the market', { timeout: 8000 })
  })
  test('sends one order after one confirmation that shows the whole order, then follows it to a fill', async ({ page }) => {
    await openFrozen(page)
    await buy(page).click()
    const dialog = confirm(page)
    await expect(dialog).toBeVisible()
    for (const text of [/Route/, /Contract/, /Cost/, /Most you can lose/, /Target/]) await expect(dialog.getByText(text).first()).toBeVisible()
    await expect(dialog.getByText(/IBKR ••••\d{4} · PAPER/)).toBeVisible()
    await dialog.getByRole('button', { name: 'Confirm BUY' }).click()
    await expect(dialog).toBeHidden()
    const result = page.getByRole('status').filter({ hasText: /Accepted by the engine in \d+ ms/ })
    await expect(result).toBeVisible()
    await expect(result).toContainText(/trade S[0-9A-Z]+/)
    await expect(result.getByText(/^(SENT|WORKING|PARTIAL|FILLED)/)).toBeVisible({ timeout: 8000 })
  })
  test('cancelling the confirmation sends nothing', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    await buy(page).click()
    await confirm(page).getByRole('button', { name: 'Cancel' }).click()
    await expect(confirm(page)).toBeHidden()
    await expect(page.getByText(/Accepted by the engine/)).toHaveCount(0)
  })
  test('B arms the order, Enter sends it, and Esc takes the arm back', async ({ page }) => {
    await openFrozen(page)
    await page.keyboard.press('b')
    await expect(page.getByText('ARMED', { exact: true })).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.getByText('ARMED', { exact: true })).toHaveCount(0)
    await page.keyboard.press('b')
    await expect(page.getByText('ARMED', { exact: true })).toBeVisible()
    await page.keyboard.press('Enter')
    await expect(page.getByRole('status').filter({ hasText: /Accepted by the engine in \d+ ms/ })).toBeVisible()
  })
  test('changing the ticket takes an armed order back, and nothing is sent', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    await page.keyboard.press('b')
    await expect(page.getByText('ARMED', { exact: true })).toBeVisible()
    await ticket(page).getByRole('button', { name: '10%', exact: true }).click()
    await expect(page.getByText('ARMED', { exact: true })).toHaveCount(0)
    await expect(page.getByText(/The ticket changed, so the order was cancelled/)).toBeVisible()
    await expect(page.getByText(/Accepted by the engine/)).toHaveCount(0)
  })
  test('quick mode skips the confirmation', async ({ page }) => {
    await openFrozen(page)
    await ticket(page).getByLabel('Quick mode').check()
    await buy(page).click()
    await expect(confirm(page)).toBeHidden()
    await expect(page.getByRole('status').filter({ hasText: /Accepted by the engine in \d+ ms/ })).toBeVisible()
  })
  test('does not send when the bid moves more than a tick while the confirmation is open, and shows the new numbers', async ({ page }) => {
    await stubApi(page, { '/api/manual': 'passthrough' })
    await signIn(page)
    // Freeze the snapshot before the page opens, so the order is never staged from any other answer.
    const wire = await readApi<{ chain: { rows: { call: Side; put: Side }[] } }>(page, '/api/manual')
    await changeStub(page, '/api/manual', { json: wire })
    await quoteAsShown(page)
    await open(page)
    await ready(page)
    await buy(page).click()
    await expect(confirm(page)).toBeVisible()
    const moved = { ...wire, chain: { ...wire.chain, rows: wire.chain.rows.map((r) => ({ ...r, call: { ...r.call, bid: r.call.bid + r.call.tick * 3, ask: r.call.ask + r.call.tick * 3 }, put: { ...r.put, bid: r.put.bid + r.put.tick * 3, ask: r.put.ask + r.put.tick * 3 } })) } }
    await changeStub(page, '/api/manual', { json: moved })
    await page.waitForTimeout(1600)
    await confirm(page).getByRole('button', { name: 'Confirm BUY' }).click()
    await expect(confirm(page).getByRole('alert')).toContainText('The market moved')
    await expect(confirm(page)).toBeVisible()
    await expect(page.getByText(/Accepted by the engine/)).toHaveCount(0)
  })
  test('sends nothing when the check quotes a bid more than a tick from the one the page priced the order on', async ({ page }) => {
    await stubApi(page, { '/api/manual': 'passthrough' })
    await signIn(page)
    const wire = await readApi<{ chain: { rows: { call: Side; put: Side }[] } }>(page, '/api/manual')
    // The page's bid lags far behind the engine's, as a page that polls can; its ask, and so its price, stays.
    const lag = (side: Side): Side => ({ ...side, bid: Number((side.bid - side.tick * 20).toFixed(2)) })
    await changeStub(page, '/api/manual', { json: { ...wire, chain: { ...wire.chain, rows: wire.chain.rows.map((r) => ({ ...r, call: lag(r.call), put: lag(r.put) })) } } })
    await open(page)
    await ready(page)
    await buy(page).click()
    await confirm(page).getByRole('button', { name: 'Confirm BUY' }).click()
    await expect(confirm(page).getByRole('alert')).toContainText('The market moved')
    await expect(page.getByText(/Accepted by the engine/)).toHaveCount(0)
  })
  test('keeps the confirmation open while the price moves by itself, and never sends a price it did not show', async ({ page }) => {
    const { before, move } = await openFrozen(page)
    await buy(page).click()
    const dialog = confirm(page)
    await expect(dialog).toContainText(`limit $${before}`)
    const after = await move(3)
    await expect(dialog).toBeVisible()
    await expect(dialog).toContainText(`limit $${before}`)
    await dialog.getByRole('button', { name: 'Confirm BUY' }).click()
    await expect(dialog.getByRole('alert')).toContainText('The market moved')
    await expect(dialog).toContainText(`limit $${after}`)
    await expect(page.getByText(/Accepted by the engine/)).toHaveCount(0)
    await dialog.getByRole('button', { name: 'Confirm BUY' }).click()
    await expect(page.getByRole('status').filter({ hasText: /Accepted by the engine in \d+ ms/ })).toBeVisible()
  })
  test('stays armed while the price moves by one tick, and sends the price it was armed at', async ({ page }) => {
    const { before, move } = await openFrozen(page)
    await page.keyboard.press('b')
    const armed = page.getByRole('status').filter({ hasText: 'ARMED' })
    await expect(armed).toContainText(`at ${before},`)
    await move(1)
    await expect(armed).toContainText(`at ${before},`)
    await page.keyboard.press('Enter')
    await expect(page.getByRole('status').filter({ hasText: /Accepted by the engine in \d+ ms/ })).toBeVisible()
  })
  test('shows the working order and the position of the instrument on screen, and exits a position after asking', async ({ page }) => {
    await signIn(page)
    await open(page)
    const positions = page.getByRole('table', { name: 'Open positions on SPX' })
    await expect(positions).toBeVisible()
    await positions.getByRole('button', { name: /^Exit / }).first().click()
    const dialog = page.getByRole('dialog', { name: /^Exit / })
    await expect(dialog).toContainText('at market')
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(dialog).toBeHidden()
    await expect(page.getByText(/accepted by the engine/)).toHaveCount(0)
  })
  test('X exits the highlighted position only after asking, and Shift+X asks before cancelling every order', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    await expect(page.getByRole('table', { name: 'Open positions on SPX' })).toBeVisible()
    await page.keyboard.press('x')
    await expect(page.getByRole('dialog', { name: /^Exit / })).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.getByRole('dialog', { name: /^Exit / })).toBeHidden()
    await page.keyboard.press('Shift+X')
    const all = page.getByRole('dialog', { name: 'Cancel every working order?' })
    await expect(all).toContainText('on every instrument')
    await all.getByRole('button', { name: 'Cancel', exact: true }).click()
    await page.keyboard.press('Shift+F')
    await expect(page.getByRole('dialog', { name: 'Close every position?' })).toBeVisible()
  })
  test('lists the open exposure that is in the way before switching the instrument, and switches only when told to', async ({ page }) => {
    await signIn(page)
    await open(page)
    await page.getByRole('tab', { name: /^SPY/ }).click()
    const conflict = page.getByRole('dialog', { name: 'Switch to SPY?' })
    await expect(conflict).toBeVisible()
    await expect(conflict).toContainText('SPX still has open exposure')
    await expect(conflict.getByText(/^Open position: SPX/).first()).toBeVisible()
    await conflict.getByRole('button', { name: /^Stay on/ }).click()
    await expect(conflict).toBeHidden()
    await expect(page.getByRole('tab', { name: /^SPX/ })).toHaveAttribute('aria-selected', 'true')
    await page.getByRole('tab', { name: /^SPY/ }).click()
    await conflict.getByRole('button', { name: 'Switch anyway' }).click()
    await expect(page.getByRole('tab', { name: /^SPY/ })).toHaveAttribute('aria-selected', 'true')
    await expect(buy(page)).toBeVisible()
  })
  test('the arrow keys switch the instrument, after the same question', async ({ page }) => {
    await signIn(page)
    await open(page)
    await ready(page)
    await page.keyboard.press('ArrowRight')
    const conflict = page.getByRole('dialog', { name: 'Switch to SPY?' })
    await expect(conflict).toBeVisible()
    await conflict.getByRole('button', { name: 'Switch anyway' }).click()
    await expect(page.getByRole('tab', { name: /^SPY/ })).toHaveAttribute('aria-selected', 'true')
  })
  test('an instrument with no open exposure switches without asking', async ({ page }) => {
    await signIn(page)
    await open(page)
    await page.getByRole('tab', { name: /^SPY/ }).click()
    await page.getByRole('dialog', { name: 'Switch to SPY?' }).getByRole('button', { name: 'Switch anyway' }).click()
    await expect(page.getByRole('tab', { name: /^SPY/ })).toHaveAttribute('aria-selected', 'true')
    await page.getByRole('tab', { name: /^QQQ/ }).click()
    await expect(page.getByRole('tab', { name: /^QQQ/ })).toHaveAttribute('aria-selected', 'true')
    await expect(page.getByRole('dialog', { name: /^Switch to/ })).toHaveCount(0)
  })
  test('links to Spreads in one line, and offers no spread ticket here', async ({ page }) => {
    await signIn(page)
    await open(page)
    await page.getByRole('button', { name: /Open Spreads/ }).click()
    await expect(page).toHaveURL(/spread-manager/)
  })
  test('says the data is unavailable when the first load fails, and recovers on its own', async ({ page }) => {
    await stubApi(page, { '/api/manual': 'offline' })
    await signIn(page)
    await page.goto('/#manual-orders')
    await expect(page.getByRole('alert').filter({ hasText: 'Data unavailable' })).toBeVisible()
    await expect(page.getByRole('heading', { level: 2, name: 'Order ticket' })).toHaveCount(0)
    await changeStub(page, '/api/manual', 'passthrough')
    await expect(page.getByRole('heading', { level: 2, name: 'Order ticket' })).toBeVisible({ timeout: 8000 })
  })
  test('keeps the last prices and says so when a refresh fails', async ({ page }) => {
    await stubApi(page, { '/api/manual': 'passthrough' })
    await signIn(page)
    await open(page)
    await changeStub(page, '/api/manual', 'offline')
    await expect(page.getByText('Manual feed STALE')).toBeVisible({ timeout: 8000 })
    await expect(page.getByText(/Showing the last figures received/)).toBeVisible()
    await expect(page.getByRole('heading', { level: 2, name: 'Order ticket' })).toBeVisible()
  })
  test('says when the positions could not be loaded instead of showing an empty strip', async ({ page }) => {
    await stubApi(page, { '/api/positions': 'offline' })
    await signIn(page)
    await open(page)
    await expect(page.getByText(/Positions and orders could not be loaded/)).toBeVisible({ timeout: 8000 })
  })
})

/** Counts the orders that leave the page, from here on. */
async function countOrders(page: Page): Promise<() => Promise<number>> {
  await page.evaluate(() => {
    const w = window as unknown as { sent: number; fetch: typeof window.fetch }
    w.sent = 0
    const inner = w.fetch
    const value: typeof window.fetch = (input, init) => {
      if (input === '/api/orders') w.sent += 1
      return inner(input, init)
    }
    Object.defineProperty(w, 'fetch', { configurable: true, value })
  })
  return () => page.evaluate(() => (window as unknown as { sent: number }).sent)
}

const focusIsNowhere = (page: Page) => page.evaluate(() => document.activeElement === document.body)

test.describe('Enter belongs to the control that has the focus', () => {
  const armed = (page: Page) => page.getByText('ARMED', { exact: true })
  const sendNow = (page: Page) => page.getByRole('button', { name: 'Send now' })
  const accepted = (page: Page) => page.getByText(/Accepted by the engine/)
  const chip = (page: Page) => ticket(page).getByRole('button', { name: '10%', exact: true })
  const tab = (page: Page) => page.getByRole('tablist', { name: 'Instruments' }).getByRole('tab', { selected: true })
  const arm = async (page: Page) => {
    await page.keyboard.press('b')
    await expect(armed(page)).toBeVisible()
  }
  const openArmable = async (page: Page) => {
    await openFrozen(page)
    return countOrders(page)
  }

  const CONTROLS: readonly (readonly [string, (page: Page) => Locator])[] = [
    ['a page of the sidebar', (page) => page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: 'Dashboard' })],
    ['a button of the header', (page) => page.getByRole('button', { name: /keys|shortcuts|\?/i }).first()],
    ['an instrument tab', tab],
    ['a chip of the ticket', chip],
    ['a button of the chart', (page) => page.getByTitle("Open this contract's chart, large")],
    ['the list of checks (a summary)', (page) => ticket(page).locator('summary')],
    ['the Disarm button', (page) => page.getByRole('button', { name: 'Disarm' })],
    ['anything with a tabindex', (page) => page.locator('[data-test-tabindex]')],
    ['anything with the role of a control', (page) => page.locator('[data-test-role]')],
    ['a link', (page) => page.locator('[data-test-link]')],
  ]
  for (const [name, control] of CONTROLS) {
    test(`Enter on ${name} sends no order`, async ({ page }) => {
      const sent = await openArmable(page)
      // Kinds that this page does not have today.
      await page.evaluate(() => {
        const put = (tag: string, attributes: Record<string, string>) => {
          const one = document.body.appendChild(document.createElement(tag))
          for (const [key, value] of Object.entries(attributes)) one.setAttribute(key, value)
          one.textContent = key(attributes)
        }
        const key = (attributes: Record<string, string>) => Object.keys(attributes).join(' ')
        put('div', { tabindex: '0', 'data-test-tabindex': '' })
        put('div', { role: 'button', tabindex: '-1', 'data-test-role': '' })
        put('a', { href: '#manual-orders', 'data-test-link': '' })
      })
      await arm(page)
      await control(page).focus()
      await expect(control(page)).toBeFocused()
      await page.keyboard.press('Enter')
      // Longer than the engine takes to answer, so an order would show.
      await page.waitForTimeout(1500)
      expect(await sent()).toBe(0)
    })
  }

  const PLACES: readonly (readonly [string, (page: Page) => Promise<unknown>])[] = [
    ['nowhere', (page) => page.evaluate(() => { (document.activeElement as HTMLElement).blur() })],
    ['on a chip', (page) => chip(page).focus()],
    ['on an instrument tab', (page) => tab(page).focus()],
  ]
  for (const [name, focus] of PLACES) {
    test(`B then Enter sends one order, with the focus ${name}`, async ({ page }) => {
      const sent = await openArmable(page)
      await focus(page)
      await arm(page)
      await expect(sendNow(page)).toBeFocused()
      await page.keyboard.press('Enter')
      await expect(accepted(page)).toBeVisible()
      expect(await sent()).toBe(1)
      // Not back to where it was: one more Enter there, on BUY above all, would be a second order.
      expect(await focusIsNowhere(page)).toBe(true)
    })
  }

  test('a focus that the owner moves to another control, which disarms, stays there', async ({ page }) => {
    await openArmable(page)
    await tab(page).focus()
    await arm(page)
    await chip(page).click()
    await expect(armed(page)).toHaveCount(0)
    await expect(chip(page)).toBeFocused()
  })

  test('a held Enter sends one order, and opens nothing behind it', async ({ page }) => {
    const sent = await openArmable(page)
    await buy(page).focus() // Enter here would ask to buy again
    await arm(page)
    for (let i = 0; i < 8; i += 1) {
      await page.keyboard.down('Enter') // each one after the first is the keyboard repeating
      await page.waitForTimeout(250)
    }
    await page.keyboard.up('Enter')
    expect(await sent()).toBe(1)
    await expect(confirm(page)).toBeHidden()
  })

  test('a held Enter on BUY asks once and confirms nothing', async ({ page }) => {
    const sent = await openArmable(page)
    await buy(page).focus()
    for (let i = 0; i < 6; i += 1) {
      await page.keyboard.down('Enter')
      await page.waitForTimeout(250)
    }
    await page.keyboard.up('Enter')
    await expect(confirm(page)).toBeVisible()
    expect(await sent()).toBe(0)
  })

  test('Space does not send from the button that B chose', async ({ page }) => {
    const sent = await openArmable(page)
    await arm(page)
    await expect(sendNow(page)).toBeFocused()
    await page.keyboard.press('Space')
    await page.waitForTimeout(1500)
    expect(await sent()).toBe(0)
    await expect(armed(page)).toBeVisible()
  })

  test('the focus goes back where it was when the order is disarmed, and Enter with the focus nowhere still sends', async ({ page }) => {
    const sent = await openArmable(page)
    await chip(page).focus()
    await arm(page)
    await page.keyboard.press('Escape')
    await expect(chip(page)).toBeFocused()
    await arm(page)
    await page.getByRole('button', { name: 'Disarm' }).click()
    await expect(chip(page)).toBeFocused()
    await arm(page)
    await page.evaluate(() => { (document.activeElement as HTMLElement).blur() })
    await page.keyboard.press('Enter')
    await expect(accepted(page)).toBeVisible()
    expect(await sent()).toBe(1)
  })

  test('the keys that exit work from a control too', async ({ page }) => {
    await openArmable(page)
    await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: 'Dashboard' }).focus()
    await page.keyboard.press('Shift+X')
    await expect(page.getByRole('dialog', { name: 'Cancel every working order?' })).toBeVisible()
  })
})
