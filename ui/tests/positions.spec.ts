// The Positions page in a browser (REQ-UI-048, T-UI-026): `openRecorded` plays what the engine
// answered in a played day, `openPositions` TEST MESSAGES for what such a day never brings.
import { expect, type Page } from '@playwright/test'
import { held, order, position, totals, waiting } from '../src/shared/positions/testData'
import { BUSY, command, ENTRY, openPositions, openRecorded } from './positionsPage'
import { test } from './replay/engine'

const panel = (page: Page) => page.getByRole('region', { name: 'Working orders' })
const table = (page: Page) => page.getByRole('table', { name: /Open positions/ }).or(page.getByRole('group', { name: 'Open positions table' }))
const row = (page: Page, id: string) => table(page).getByRole('row').filter({ hasText: `#${id}` }).first()
const dialog = (page: Page, name: RegExp) => page.getByRole('dialog', { name })
const ACCEPTED = 'accepted by Intellect'
const ONE = { positions: held([position()]), orders: [order()] }

test('protection shows its real state, a stuck exit its step and cause, and the panel stands above the positions', async ({ page, engine }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  page.on('console', (said) => { if (said.type() === 'error') problems.push(said.text()) })
  await openPositions(page, engine, BUSY)
  await expect(row(page, 'T-A')).toContainText('Covered')
  await expect(row(page, 'T-B')).toContainText('Not covered')
  await expect(page.getByText(/Exit: .*An earlier sell may still be working.*you are short\./)).toBeVisible()
  await expect(page.getByText(/This position is short/)).toBeVisible()
  await expect(panel(page).getByRole('row').filter({ hasText: '#T-N' })).toContainText('no position yet')
  await expect(panel(page)).toContainText('Refused by the broker: Price outside the range.')
  await expect(panel(page)).toContainText('“Order price is invalid”')
  await expect(page.getByRole('region', { name: 'Sales not counted in any trade' })).toContainText('Sold 1 SPX 5970 Call at $5.10')
  const above = await panel(page).boundingBox()
  const below = await table(page).first().boundingBox()
  expect((above?.y ?? Infinity) < (below?.y ?? 0)).toBe(true)
  await expect(page.getByText('Broker Connected')).toBeVisible()
  await expect(page.getByText(/Updated \d\d:\d\d:\d\d ET · 3 positions/)).toBeVisible()
  await expect(page.getByText('6h 00m')).toBeVisible()
  expect(problems).toEqual([])
})

test('the simulator is not a connected broker', async ({ page, engine }) => {
  await openPositions(page, engine, { ...ONE, venues: [{ id: 'ibkr', state: 'DOWN', accounts: [] }, { id: 'sim', state: 'READY', accounts: [] }] })
  await expect(page.getByText('Broker Offline')).toBeVisible()
  await expect(page.getByText('Broker Connected')).toHaveCount(0)
})
test('nothing open reads as nothing open', async ({ page, engine }) => {
  await openPositions(page, engine, { positions: held([], { totals: { real: totals({ positions: 0, working_orders: 0 }), dry_run: totals({ positions: 0, working_orders: 0 }) } }), orders: [] })
  await expect(page.getByText('No open positions', { exact: true })).toBeVisible()
  await expect(panel(page)).toContainText('No working orders.')
  await expect(page.getByRole('button', { name: /Close all/ })).toBeDisabled()
  await expect(panel(page).getByRole('button', { name: /Cancel all/ })).toBeDisabled()
})

test('one press of Sell sends one command after a confirmation, and the list follows the engine', async ({ page, engine }) => {
  const { replay, strategy } = await openRecorded(page, engine, 'positions-flatten')
  await expect(row(page, strategy)).toContainText('Covered')
  await row(page, strategy).getByRole('button', { name: 'Sell' }).click()
  const asked = dialog(page, /Sell at market\?/)
  await expect(asked).toContainText(`Sell all 4 contracts of SPX 6015 Call (#${strategy})`)
  await asked.getByRole('button', { name: 'Sell at market' }).dblclick()
  await expect(page.getByText(ACCEPTED)).toBeVisible()
  await expect(page.getByText('No open positions', { exact: true })).toBeVisible()
  expect(replay.misses).toEqual([])
})

test('Close all names both positions, and one command sells them', async ({ page, engine }) => {
  const { strategy, manual } = await openRecorded(page, engine, 'positions-flatten-all')
  await page.getByRole('button', { name: /Close all/ }).click()
  const asked = dialog(page, /Close every position\?/)
  for (const id of [strategy, manual]) await expect(asked).toContainText(`SPX 6015 Call (#${id})`)
  await asked.getByRole('button', { name: 'Close all positions' }).click()
  await expect(page.getByText('No open positions', { exact: true })).toBeVisible()
  await expect(panel(page)).toContainText('No working orders.')
})

test('an entry that filled in part shows both numbers, and what is held is covered', async ({ page, engine }) => {
  const { manual } = await openRecorded(page, engine, 'positions-partial-fill')
  const entry = panel(page).getByRole('row').filter({ hasText: 'BUY' })
  await expect(entry).toContainText(`#${manual}`)
  await expect(entry).toContainText('×20')
  await expect(entry).toContainText('12 filled')
  await expect(row(page, manual)).toContainText('Covered')
})

test('a close that waits for the broker is asked again by the page, and only the yes sends it with the flag', async ({ page, engine }) => {
  await openPositions(page, engine, { positions: held([waiting('T-A')]), orders: [] }, [command('positions.flatten', { trade_id: 'T-A', position_unconfirmed: true })])
  const asked = dialog(page, /Sell without the broker’s answer\?/)
  await expect(asked).toContainText('If you already sold there, this sale opens a short position.')
  await expect(row(page, 'T-A')).toContainText('Covered, not confirmed')
  await asked.getByRole('button', { name: 'Sell anyway' }).click()
  await expect(page.getByText(ACCEPTED)).toBeVisible()
  await expect(page.getByRole('dialog')).toHaveCount(0)
})

test('Close all asks once for those that wait and sells them only with the tick', async ({ page, engine }) => {
  const stands = { positions: held([waiting('T-A'), position({ trade_id: 'T-B' })]), orders: [] }
  await openPositions(page, engine, stands, [command('positions.flatten_all', {}, { command_id: 'recorded-id', left_out: [{ trade_id: 'T-A', reason_code: 'R', message: 'The broker has not said what is held' }] })])
  await dialog(page, /Sell without/).getByRole('button', { name: 'Cancel' }).click()
  await page.getByRole('button', { name: /Close all/ }).click()
  const asked = dialog(page, /Close every position\?/)
  await expect(asked.getByRole('checkbox', { name: /Sell these too: SPX 5970 Call \(#T-A\)/ })).not.toBeChecked()
  await asked.getByRole('button', { name: 'Close all positions' }).click()
  await expect(page.getByText('Not sold: #T-A: The broker has not said what is held.')).toBeVisible()
})

// 19 §4 (ADR-0060): Cancel all names each order it could not cancel, with the refusal of that order.
test('Cancel all names the order that it could not cancel and why', async ({ page, engine }) => {
  const left = { command_id: 'recorded-id', left_out: [{ order_id: 'o-1', reason_code: 'R', message: 'The broker has not answered the order yet' }] }
  await openPositions(page, engine, ONE, [command('orders.cancel_all', {}, left)])
  await panel(page).getByRole('button', { name: /Cancel all/ }).click()
  await dialog(page, /Cancel every working order\?/).getByRole('button', { name: 'Cancel all orders' }).click()
  await expect(page.getByText('Not cancelled: #o-1: The broker has not answered the order yet.')).toBeVisible()
})
test('after a lost answer the page says so, asks what stands and sends nothing again', async ({ page, engine }) => {
  const replay = await openPositions(page, engine, ONE)
  await row(page, 'T-A').getByRole('button', { name: 'Sell' }).click()
  await dialog(page, /Sell at market\?/).getByRole('button', { name: 'Sell at market' }).click()
  await expect(page.getByText(/not known whether your order arrived\. Nothing was sent again/)).toBeVisible()
  await page.waitForTimeout(2500)
  expect(replay.misses.filter((one) => one.startsWith('positions_flatten'))).toHaveLength(1)
  replay.misses.length = 0
})

test('a refusal is shown with its reason', async ({ page, engine }) => {
  const refused = { reason_code: 'MARKET_SELL_REFUSED_LIVE_SELL', message: 'An earlier sell may still be working', evidence: {} }
  await openPositions(page, engine, ONE, [command('orders.cancel', { order_id: 'o-1' }, refused)])
  await panel(page).getByRole('button', { name: 'Cancel', exact: true }).click()
  const asked = dialog(page, /Cancel Intellect’s sell order\?/)
  await expect(asked).toContainText('moves to "You manage"')
  await asked.getByRole('button', { name: 'Cancel the order' }).click()
  await expect(page.getByText(/An earlier sell may still be working \(MARKET_SELL_REFUSED_LIVE_SELL\)/)).toBeVisible()
})

test('a refusal stays, naming its trade, when another sale is accepted, until it is dismissed', async ({ page, engine }) => {
  const refused = { reason_code: 'SESSION_CLOSED', message: 'The session is closed', evidence: {} }
  await openPositions(page, engine, { positions: held([position(), position({ trade_id: 'T-B' })]), orders: [] }, [
    command('positions.flatten', { trade_id: 'T-A' }, refused), command('positions.flatten', { trade_id: 'T-B' }),
  ])
  for (const id of ['T-A', 'T-B']) {
    await row(page, id).getByRole('button', { name: 'Sell' }).click()
    await dialog(page, /Sell at market\?/).getByRole('button', { name: 'Sell at market' }).click()
  }
  const failed = page.getByRole('alert').filter({ hasText: '#T-A' })
  await expect(page.getByText(ACCEPTED)).toBeVisible()
  await expect(failed).toContainText('The session is closed (SESSION_CLOSED)')
  await failed.getByRole('button', { name: 'Dismiss' }).click()
  await expect(failed).toHaveCount(0)
  await expect(page.getByText(ACCEPTED)).toBeVisible()
})

test('an entry without a position is cancelled, and the refusal of its change is shown', async ({ page, engine }) => {
  const { manual } = await openRecorded(page, engine, 'positions-entry')
  const entry = panel(page).getByRole('row').filter({ hasText: `#${manual}` })
  await expect(entry).toContainText('no position yet · placed by you')
  await entry.getByRole('button', { name: 'Modify' }).click()
  const form = dialog(page, /Change order on/)
  await form.getByLabel('New limit price').fill('4.40')
  await form.getByRole('button', { name: 'Change order' }).click()
  await expect(page.getByRole('alert')).toContainText('(INVALID_SHAPE)')
  await entry.getByRole('button', { name: 'Cancel', exact: true }).click()
  await dialog(page, /Cancel this order\?/).getByRole('button', { name: 'Cancel order' }).click()
  await expect(page.getByText(`Cancel of the BUY order on #${manual}: ${ACCEPTED}`)).toBeVisible()
  await expect(entry).toHaveCount(0)
})

// The simulator changes no order that works, so an accepted change is a test message.
test('an entry without a position can be changed', async ({ page, engine }) => {
  await openPositions(page, engine, { positions: held([]), orders: [ENTRY] }, [command('orders.modify', { order_id: 'o-2', limit_px: '4.6', qty: '2' })])
  await panel(page).getByRole('button', { name: 'Modify' }).click()
  const form = dialog(page, /Change order on #T-N/)
  await form.getByLabel('New limit price').fill('4.60')
  await form.getByRole('button', { name: 'Change order' }).click()
  await expect(page.getByText(ACCEPTED)).toBeVisible()
})

// 19 §4 and 16 §7 (ADR-0060): the order says who placed it, so an automated entry is known before it holds anything.
test('an automated entry without a position says so, and its change offers no larger size or price', async ({ page, engine }) => {
  await openPositions(page, engine, { positions: held([]), orders: [{ ...ENTRY, origin: 'STRATEGY' }] })
  await expect(panel(page).getByRole('row').filter({ hasText: '#T-N' })).toContainText('no position yet · placed by Intellect')
  await panel(page).getByRole('button', { name: 'Modify' }).click()
  await expect(dialog(page, /Change order on #T-N/)).toContainText('The engine sized this entry.')
})
test('taking over and handing back are each confirmed, and a limit exit is sent only with a good price', async ({ page, engine }) => {
  const { strategy } = await openRecorded(page, engine, 'positions-manage')
  const who = page.getByRole('combobox', { name: `Management of ${strategy}` })
  await who.selectOption('USER_MANAGED')
  await dialog(page, /Manage .* yourself\?/).getByRole('button', { name: 'You manage it' }).click()
  await expect(who).toHaveValue('USER_MANAGED')
  await who.selectOption('SYSTEM_MANAGED')
  await dialog(page, /Hand .* back to Intellect\?/).getByRole('button', { name: 'Hand it back' }).click()
  await expect(page.getByText(`Intellect manages #${strategy}: ${ACCEPTED}`)).toBeVisible()
  await expect(who).toHaveValue('SYSTEM_MANAGED')
  await row(page, strategy).getByRole('button', { name: 'Limit' }).click()
  const form = dialog(page, /Limit exit for/)
  await expect(form.getByLabel('Sell limit price')).toHaveValue('5.90')
  await form.getByLabel('Sell limit price').fill('0')
  await form.getByRole('button', { name: 'Place limit exit' }).click()
  await expect(form.getByRole('alert')).toBeVisible()
  await form.getByLabel('Sell limit price').fill('6.10')
  await form.getByRole('button', { name: 'Place limit exit' }).click()
  await expect(page.getByText(/Your own sell order is working/)).toBeVisible()
  await expect(panel(page).getByRole('row').filter({ hasText: 'SELL' })).toContainText('$6.10')
})

test('orders that never came are unknown, not live and not none, and Cancel all stays', async ({ page, engine }) => {
  const unreadable = { positions: held([position()]), orders: [{ ...order(), state: 'NO_SUCH_STATE' as never }] }
  const replay = await openPositions(page, engine, unreadable)
  await expect(page.getByText('Orders feed UNKNOWN')).toBeVisible()
  await expect(panel(page)).toContainText('The working orders are not known yet.')
  for (const button of await page.getByRole('button', { name: /Cancel all/ }).all()) await expect(button).toBeEnabled()
  // The unreadable orders make the page ask for them once more, which no exchange answers.
  expect(replay.misses.every((one) => one.startsWith('resync'))).toBe(true)
  replay.misses.length = 0
})

test('the age of a quote counts on, and a refused entry is not called a position to come', async ({ page, engine }) => {
  await openPositions(page, engine, { positions: held([position()]), orders: [{ ...ENTRY, state: 'REJECTED' }] })
  await expect(row(page, 'T-A').getByTitle('Age of this quote')).toHaveText(/^[3-9]\.\ds$/, { timeout: 8000 })
  await expect(panel(page)).toContainText('#T-N')
  await expect(panel(page)).not.toContainText('no position yet')
})

test('the record of an order opens from its status', async ({ page, engine }) => {
  const { manual } = await openRecorded(page, engine, 'positions-entry')
  await panel(page).getByRole('button', { name: `open the record of the order on #${manual}` }).click()
  await expect(dialog(page, /Order record/)).toContainText('SPXW:SPX:20270310:6015:C')
})

test('a broker question that is no longer answered marks the page as old', async ({ page, engine }) => {
  let silent = false
  await openPositions(page, engine, ONE, [], { options: { before: (name) => (silent && name === 'venues_list' ? new Promise<void>(() => undefined) : undefined) } })
  await expect(page.getByText('Orders feed LIVE')).toBeVisible()
  silent = true
  await expect(page.getByText('Orders feed STALE')).toBeVisible({ timeout: 30_000 })
  await expect(row(page, 'T-A')).toContainText('Covered (old)')
})

test('when the engine stops answering, nothing still reads as current', async ({ page, engine }) => {
  await openPositions(page, engine, ONE)
  await expect(row(page, 'T-A')).toContainText('Covered')
  await page.evaluate(() => { (window as unknown as { replaySilent: boolean }).replaySilent = true })
  await expect(row(page, 'T-A')).toContainText('Covered (old)', { timeout: 20_000 })
  await expect(page.getByText('Orders feed STALE')).toBeVisible()
  await expect(row(page, 'T-A').getByRole('button', { name: 'Sell' })).toBeDisabled()
})
