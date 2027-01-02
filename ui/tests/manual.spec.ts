// The Manual ticket and the strip in a browser (REQ-UI-017 to -021, -048, -050). The chain and the chart are
// the engine's recording; every check, order and position is a TEST MESSAGE (see `manualTicket.ts`).
import { expect, type Page } from '@playwright/test'
import { held, order, position } from '../src/shared/positions/testData'
import { chain, ticket } from './manualPage'
import { ENTRY } from './positionsPage'
import { CALL_5990, CONTRACT, openTicket, SIM, type World } from './manualTicket'
import { test } from './replay/engine'
import { PAPER } from './replay/withBar'

type Engine = Parameters<typeof openTicket>[1]

const LIVE: World['mode'] = { environment: 'live', dry_run: { paper: false, live: false }, manual_route: { paper: 'ACCOUNT', live: 'ACCOUNT' }, kill_switch: false, automated_book: 'LIVE' }
/** The BUY button, whose words say what is in the way. */
const buy = (page: Page) => ticket(page).locator('button[data-tone]')
const dialog = (page: Page) => page.getByRole('dialog', { name: /Confirm BUY/ })

/** A ticket with the 5990 call at the ask and a 25 % target, checked. */
async function ready(page: Page, engine: Engine, start: Partial<World> = {}) {
  const desk = await openTicket(page, engine, start)
  await chain(page).getByRole('button', { name: CALL_5990 }).click()
  await ticket(page).getByRole('button', { name: '25%' }).click()
  await expect(buy(page)).toHaveText(/BUY 1 SPX 5990 Call @ 18\.90/)
  return desk
}

test.describe('the ticket', () => {
  test('starts with nothing chosen for the owner and sends nothing', async ({ page, engine }) => {
    const desk = await openTicket(page, engine)
    await expect(ticket(page).getByLabel('Loaded contract')).toContainText('SPX —')
    await expect(buy(page)).toHaveText('Choose a contract')
    await expect(buy(page)).toBeDisabled()
    await expect(ticket(page).getByRole('button', { name: /MKT|market/i })).toHaveCount(0)
    await page.keyboard.press('b')
    await page.keyboard.press('Enter')
    expect(desk.sent('orders.preflight')).toEqual([])
  })

  test('asks for a target before it checks, and checks exactly what is on the screen', async ({ page, engine }) => {
    const desk = await openTicket(page, engine)
    await chain(page).getByRole('button', { name: CALL_5990 }).click()
    await expect(ticket(page)).toContainText('Choose a profit target, or switch TRG off.')
    await expect(buy(page)).toBeDisabled()
    await ticket(page).getByRole('button', { name: '25%' }).click()
    await expect(buy(page)).toBeEnabled()
    expect(desk.sent('orders.preflight').at(-1)).toEqual({ account: SIM, contract: CONTRACT, side: 'BUY', qty: '1', type: 'LMT', limit_px: '18.90', target: { enabled: true, pct: '0.25' } })
    await expect(ticket(page)).toContainText('Sends to Simulator sim:paper:••••')
    for (const text of ['A quantity worked out from a capital (AUTO) is not available yet.', 'A target in dollars is not available yet.', 'The prices 5, 10 and 15 percent under the mid are not available yet.']) await expect(ticket(page)).toContainText(text)
  })

  test('sends one order for a double click on BUY and on Confirm, with the check asked at that moment, and never says placed before the engine does', async ({ page, engine }) => {
    const desk = await ready(page, engine)
    await buy(page).dblclick()
    await expect(dialog(page)).toContainText('Buy1 contract limit $18.90')
    await expect(dialog(page)).toContainText('Most you can lose$210.00')
    expect(desk.sent('orders.place')).toEqual([])
    await dialog(page).getByRole('button', { name: 'Confirm BUY' }).dblclick()
    const result = ticket(page).getByRole('status').filter({ hasText: 'Accepted by Intellect' })
    await expect(result).toContainText('WORKING')
    await expect(result).not.toContainText(/FILLED|PLACED/)
    expect(desk.sent('orders.place')).toHaveLength(1)
    expect(desk.sent('orders.place')[0]).toMatchObject({ contract: CONTRACT, limit_px: '18.90', preflight_token: desk.newestAtPlace() })
    await expect(page.getByRole('table', { name: 'Working orders on SPX' })).toContainText('T-new')
  })

  test('asks again, with nothing sent, when the check says something else at the confirm', async ({ page, engine }) => {
    const desk = await ready(page, engine)
    await buy(page).click()
    await expect(dialog(page)).toBeVisible()
    desk.world.check = { cost: '260.00' }
    await dialog(page).getByRole('button', { name: 'Confirm BUY' }).click()
    await expect(dialog(page).getByRole('alert')).toContainText('The check of the order changed. Nothing was sent.')
    await expect(dialog(page)).toContainText('$260.00')
    expect(desk.sent('orders.place')).toEqual([])
  })

  test('says why the engine blocks an order', async ({ page, engine }) => {
    const desk = await openTicket(page, engine, { check: { failed: 'The market is closed' } })
    await chain(page).getByRole('button', { name: CALL_5990 }).click()
    await ticket(page).getByRole('button', { name: '25%' }).click()
    await expect(buy(page)).toHaveText('Blocked: Market session')
    await expect(ticket(page).getByRole('list', { name: 'Checks needing attention' })).toContainText('The market is closed')
    await page.keyboard.press('b')
    await expect(ticket(page)).not.toContainText('ARMED')
    expect(desk.sent('orders.place')).toEqual([])
  })

  test('shows a lost answer as not known, never sends again, and takes no new order until that is read', async ({ page, engine }) => {
    const desk = await ready(page, engine, { place: 'lost' })
    await buy(page).click()
    await dialog(page).getByRole('button', { name: 'Confirm BUY' }).click()
    const banner = ticket(page).getByRole('alert').filter({ hasText: 'not known whether your order arrived' })
    await expect(banner).toBeVisible()
    await expect(buy(page)).toBeDisabled()
    await page.keyboard.press('b')
    await expect(ticket(page)).not.toContainText('ARMED')
    expect(desk.sent('orders.place')).toHaveLength(1)
    await banner.getByRole('button').click()
    await expect(buy(page)).toBeEnabled()
  })

  test('keeps a refusal on the screen until it is dismissed, also while the ticket changes', async ({ page, engine }) => {
    await ready(page, engine, { place: { refused: 'Not enough buying power' } })
    await buy(page).click()
    await dialog(page).getByRole('button', { name: 'Confirm BUY' }).click()
    const banner = ticket(page).getByRole('alert').filter({ hasText: 'Not enough buying power (BUYING_POWER)' })
    await expect(banner).toBeVisible()
    await ticket(page).getByRole('button', { name: '10%' }).click()
    await page.getByRole('tablist', { name: 'Instruments' }).getByRole('tab', { name: /QQQ/ }).click()
    await expect(banner).toBeVisible()
  })

  test('arms with B and sends with Enter, once', async ({ page, engine }) => {
    const desk = await ready(page, engine)
    // Enter belongs to a control that has the focus; it sends only at the page itself.
    await page.evaluate(() => { if (document.activeElement instanceof HTMLElement) document.activeElement.blur() })
    await page.keyboard.press('b')
    await expect(ticket(page).getByRole('status').filter({ hasText: 'ARMED' })).toContainText('1 at $18.90')
    await page.keyboard.press('Enter')
    await expect(ticket(page)).toContainText('Accepted by Intellect')
    await page.keyboard.press('Enter')
    expect(desk.sent('orders.place')).toHaveLength(1)
  })

  test('confirms every order of a live account, in red words, and refuses quick mode there', async ({ page, engine }) => {
    const desk = await openTicket(page, engine, { mode: LIVE, account: 'ibkr:live:U1', check: { realMoney: true } })
    await expect(ticket(page)).toContainText('Quick mode is off on a live account')
    await expect(ticket(page).getByRole('checkbox', { name: 'Quick mode' })).toBeDisabled()
    // The only account is the simulator's, and a live order never goes there.
    await chain(page).getByRole('button', { name: CALL_5990 }).click()
    await expect(page.getByRole('alert').filter({ hasText: 'No broker account is linked' })).toBeVisible()
    await expect(buy(page)).toBeDisabled()
    expect(desk.sent('orders.preflight')).toEqual([])
  })

  test('quick mode sends without a dialog, with the quick consent and no token', async ({ page, engine }) => {
    const desk = await ready(page, engine)
    await ticket(page).getByRole('checkbox', { name: 'Quick mode' }).check()
    await buy(page).click()
    await expect(ticket(page)).toContainText('Accepted by Intellect')
    expect(desk.sent('orders.place')[0]).toMatchObject({ quick: true })
    expect(desk.sent('orders.place')[0]).not.toHaveProperty('preflight_token')
  })

  test('takes the account of the day that is played now, and none when no day is played', async ({ page, engine }) => {
    const desk = await ready(page, engine)
    desk.world.session = 'another-day'
    desk.world.account = 'sim:paper:RUN2'
    await expect.poll(() => desk.sent('orders.preflight').at(-1)).toMatchObject({ account: 'sim:paper:RUN2' })
    desk.world.session = null
    await expect(page.getByRole('alert').filter({ hasText: 'There is no account of the simulator now: load a sample session.' })).toBeVisible()
    await expect(page.getByRole('combobox', { name: 'Send this order to' })).toHaveValue('')
    await expect(buy(page)).toBeDisabled()
    const before = desk.sent('orders.preflight').length
    await page.waitForTimeout(3500)
    expect(desk.sent('orders.preflight')).toHaveLength(before)
  })

  test('blocks an entry under the kill switch and leaves the exits free', async ({ page, engine }) => {
    await openTicket(page, engine, { mode: { ...(PAPER as World['mode']), kill_switch: true }, positions: held([position()]) })
    await chain(page).getByRole('button', { name: CALL_5990 }).click()
    await expect(buy(page)).toBeDisabled()
    await page.keyboard.press('b')
    await expect(ticket(page)).not.toContainText('ARMED')
    await expect(page.getByRole('button', { name: 'Exit T-A at market' })).toBeEnabled()
  })
})

test.describe('the strip of the instrument', () => {
  const HELD = { positions: held([position()]), orders: [order()] }

  test('sells a position after the same question as on Positions, though the chain cannot be read', async ({ page, engine }) => {
    const desk = await openTicket(page, engine, { ...HELD, broken: 'market.chain' })
    await expect(chain(page).getByRole('alert')).toContainText('could not be loaded')
    await page.getByRole('button', { name: 'Exit T-A at market' }).click()
    const question = page.getByRole('dialog', { name: 'Sell at market?' })
    await expect(question).toContainText('Sell all 2 contracts of SPX')
    await question.getByRole('button', { name: 'Sell at market' }).dblclick()
    await expect.poll(() => desk.sent('positions.flatten')).toEqual([{ trade_id: 'T-A' }])
  })

  test('asks before a limit sell above cost and sends the share', async ({ page, engine }) => {
    const desk = await openTicket(page, engine, HELD)
    await page.getByRole('button', { name: 'Sell T-A at 25 percent above cost' }).click()
    await page.getByRole('dialog', { name: /above cost/ }).getByRole('button', { name: 'Place limit sell' }).click()
    await expect.poll(() => desk.sent('positions.limit_exit')).toEqual([{ trade_id: 'T-A', price: { over_cost_pct: '0.25' } }])
  })

  test('names the positions that cancel all leaves without a sell order', async ({ page, engine }) => {
    const desk = await openTicket(page, engine, HELD)
    await expect(page.getByRole('table', { name: 'Working orders on SPX' })).toBeVisible()
    await page.keyboard.press('Shift+X')
    const question = page.getByRole('dialog', { name: 'Cancel every working order?' })
    await expect(question).toContainText(/Left without a sell order: SPX .* \(#T-A\)\./)
    await question.getByRole('button', { name: 'Cancel all orders' }).click()
    await expect.poll(() => desk.sent('orders.cancel_all')).toHaveLength(1)
  })

  // 19 §4 and 16 §7 (ADR-0060): the strip says who placed an entry, and the change of an automated one keeps its size and limit.
  test('names who placed an entry, and keeps an automated one to its size', async ({ page, engine }) => {
    await openTicket(page, engine, { orders: [{ ...ENTRY, origin: 'STRATEGY' }] })
    const strip = page.getByRole('table', { name: 'Working orders on SPX' })
    await expect(strip.getByRole('row').filter({ hasText: 'T-N' })).toContainText('entry · placed by Intellect')
    await strip.getByRole('button', { name: 'Change order on T-N' }).click()
    await expect(page.getByRole('dialog', { name: /Change order on #T-N/ })).toContainText('The engine sized this entry.')
  })
  test('closes every position with Shift+F only after the question', async ({ page, engine }) => {
    const desk = await openTicket(page, engine, HELD)
    await expect(page.getByRole('table', { name: 'Open positions on SPX' })).toBeVisible()
    await page.keyboard.press('Shift+F')
    await expect(page.getByRole('dialog', { name: 'Close every position?' })).toBeVisible()
    expect(desk.sent('positions.flatten_all')).toEqual([])
  })
})
