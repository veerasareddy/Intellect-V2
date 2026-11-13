// Drives the main V1 actions with the exact payloads the V1 services send, and checks the V2
// mock engine's answer through the same read routes the V1 screens use.
import { expect, test, type Page } from '@playwright/test'

async function login(page: Page) {
  await page.goto('/login')
  await page.waitForTimeout(1200)
  await page.locator('input[type="text"]').first().fill('veera')
  await page.locator('input[type="password"]').first().fill('mock')
  await page.locator('input[type="password"]').first().press('Enter')
  await page.waitForTimeout(1500)
  await page.evaluate(() => { window.location.hash = 'manual-orders' })
  await page.waitForTimeout(1500)
}

const call = (page: Page, method: string, path: string, body?: unknown) =>
  page.evaluate(async ([m, p, b]) => {
    const r = await fetch(p as string, { method: m as string, headers: { 'Content-Type': 'application/json' }, body: b === undefined ? undefined : JSON.stringify(b) })
    return { status: r.status, body: await r.json() }
  }, [method, path, body] as const)

test('manual BUY, cancel, limit exit, market exit, spread, dry run', async ({ page }) => {
  test.setTimeout(120_000)
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(String(e)))
  await login(page)

  const ladder = (await call(page, 'GET', '/api/v2/options/delta-ladder/SPX')).body
  const atm = ladder.calls.find((r: { is_atm: boolean }) => r.is_atm) ?? ladder.calls[Math.floor(ladder.calls.length / 2)]
  // The scenario's IBKR book sits near risk.max_open_positions, so the filled BUY goes to Tastytrade.
  const order = { symbol: 'SPX', right: 'C', strike: atm.strike, action: 'BUY', quantity: 1, order_type: 'MKT', limit_price: null, broker: 'tastytrade' }
  // A limit at the ask can rest when the ask ticks up, so the filled BUY is a market order.

  // 1. a resting BUY 15% under the mid (inside the V2 fat-finger band), then cancel it (first, so the V2 max-positions rule of 5 is not hit)
  const far = ladder.calls[0]
  const rest = await call(page, 'POST', '/api/v2/manual/quick-order', { symbol: 'SPX', right: 'C', strike: far.strike, action: 'BUY', quantity: 1, order_type: 'LMT', limit_price: +(Math.round(far.mid * 0.85 * 10) / 10).toFixed(2), sell_percentage: 25, trg_mode: false, broker: 'ibkr' })
  expect(rest.status, JSON.stringify(rest.body)).toBe(200)
  const resting = (await call(page, 'GET', '/api/orders/status')).body.data.open_orders.find((o: { action: string; strike: number }) => o.action === 'BUY' && o.strike === far.strike)
  expect(resting, 'resting BUY visible in open_orders').toBeTruthy()
  const cancel = await call(page, 'POST', '/api/trade/cancel-order', { order_id: resting.order_id, confirm: true })
  expect(cancel.status, JSON.stringify(cancel.body)).toBe(200)

  // 2. preflight → order (the Manual Orders BUY path)
  const pf = await call(page, 'POST', '/api/v2/manual/preflight', order)
  expect(pf.status, JSON.stringify(pf.body)).toBe(200)
  expect(pf.body.can_submit, JSON.stringify(pf.body)).toBe(true)
  const buy = await call(page, 'POST', '/api/v2/manual/order', { ...order, preflight_token: pf.body.preflight_token, confirm: true, sell_percentage: 25, trg_mode: false })
  expect(buy.status, JSON.stringify(buy.body)).toBe(200)
  const conId = await expect.poll(async () => {
    const st = (await call(page, 'GET', '/api/orders/status')).body.data
    return st.positions_raw.find((p: { strike: number; right: string; broker: string }) => p.strike === atm.strike && p.right === 'C' && p.broker === 'tastytrade')?.con_id ?? null
  }, { timeout: 20_000 }).not.toBeNull().then(async () => {
    const st = (await call(page, 'GET', '/api/orders/status')).body.data
    return st.positions_raw.find((p: { strike: number; right: string; broker: string }) => p.strike === atm.strike && p.right === 'C' && p.broker === 'tastytrade').con_id as number
  })

  // 3. limit exit, then market exit on the filled position
  const lim = await call(page, 'POST', '/api/trade/limit-sell', { con_id: conId, price: +(Math.round(atm.ask * 1.5 * 10) / 10).toFixed(2), confirm: true })
  expect(lim.status, JSON.stringify(lim.body)).toBe(200)
  const mkt = await call(page, 'POST', '/api/trade/emergency-sell', { con_id: conId, confirm: true })
  expect(mkt.status, JSON.stringify(mkt.body)).toBe(200)
  await expect.poll(async () => (await call(page, 'GET', '/api/orders/status')).body.data.positions_raw.some((p: { con_id: number }) => p.con_id === conId), { timeout: 15_000 }).toBe(false)

  // 4. a put credit spread through the Spread Manager route
  const puts = ladder.puts as { strike: number; bid: number }[]
  const k = puts.findIndex((p) => p.strike === atm.strike)
  const spread = await call(page, 'POST', '/api/v2/manual/spread-quick-order', { symbol: 'SPX', strategy_type: 'credit_spread', direction: 'PUT', short_strike: puts[k - 2]!.strike, long_strike: puts[k - 3]!.strike, quantity: 1, limit_price: 1.0, broker: 'ibkr' })
  expect(spread.status, JSON.stringify(spread.body)).toBe(200)
  await expect.poll(async () => {
    const w = (await call(page, 'GET', '/api/v2/manual/spread-working-orders')).body.count
    const o = (await call(page, 'GET', '/api/v2/manual/spread-positions')).body.count
    return w + o
  }, { timeout: 10_000 }).toBeGreaterThan(0)

  // 5. Dry Run on and off
  expect((await call(page, 'POST', '/api/system/dry-run?enabled=true')).status).toBe(200)
  expect((await call(page, 'GET', '/api/system/safety-status')).body.dry_run).toBe(true)
  expect((await call(page, 'POST', '/api/system/dry-run?enabled=false')).status).toBe(200)
  expect((await call(page, 'GET', '/api/system/safety-status')).body.dry_run).toBe(false)

  // 6. an opening SELL is refused by name, not silently turned into a BUY
  const sell = await call(page, 'POST', '/api/v2/manual/quick-order', { ...order, action: 'SELL', sell_percentage: 25, trg_mode: false })
  expect(sell.status).toBe(400)

  expect(await page.evaluate(() => window.__mockMissing)).toEqual([])
  expect(await page.evaluate(() => window.__intellectBlocked)).toEqual([])
  expect(errors).toEqual([])
})
