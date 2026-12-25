import { describe, expect, it } from 'vitest'
import type { OptionView } from '@/data/manual'
import { buildRequest, sameRequest } from './request'
import { initialTicket, ticketReducer } from './ticket'
const option: OptionView = {
  contract_id: 'SPXW:SPX:20261112:5950:C', label: 'SPX 5950C', itm: false, bid: 2, ask: 2.1, mid: 2.05, delta: 0.5, iv: 20, age_ms: 0, moxy: 'bull', tick: 0.05,
  entry_prices: [{ key: 'ASK', label: 'Ask', price: 2.1 }, { key: 'MID', label: 'Mid', price: 2.05 }, { key: 'D5', label: 'Mid −5%', price: 2 }],
}
const base = initialTicket({ delta: 0.3, capital: 5000, target_pct: 25, quick_mode: false })
describe('buildRequest', () => {
  it('builds a limit order at the ask with automatic quantity from the configured defaults', () => {
    const b = buildRequest(base, option)
    expect(b).toMatchObject({ ok: true, price: '2.1' })
    expect(b.ok && b.request).toEqual({ contract_id: option.contract_id, order_type: 'LMT', limit_px: '2.1', qty_mode: 'AUTO', qty: 0, capital: 5000, target: { enabled: true, pct: 25 } })
  })
  it('asks for a contract before anything else', () => {
    const none = buildRequest(base, null)
    expect(!none.ok && none.reason).toContain('Choose a contract')
  })
  it('sends no price for a market order', () => {
    const b = buildRequest(ticketReducer(base, { kind: 'type', type: 'MKT' }), option)
    expect(b.ok && b.request.limit_px).toBeUndefined()
    expect(b.ok && b.price).toBeNull()
  })
  it('uses a price the owner typed exactly as typed, and refuses one that is not a price', () => {
    const typed = buildRequest(ticketReducer(base, { kind: 'custom', text: ' 2.15 ' }), option)
    expect(typed.ok && typed.request.limit_px).toBe('2.15')
    for (const bad of ['', 'abc', '-1', '0', '1.23456']) expect(buildRequest(ticketReducer(base, { kind: 'custom', text: bad }), option).ok).toBe(false)
  })
  it('reads the quantity only in manual mode, as a whole number of at least 1', () => {
    expect(buildRequest(ticketReducer(base, { kind: 'qty', text: '7' }), option)).toMatchObject({ ok: true, request: { qty_mode: 'MAN', qty: 7 } })
    for (const bad of ['', '0', '1.5', 'x']) expect(buildRequest(ticketReducer(base, { kind: 'qty', text: bad }), option).ok).toBe(false)
  })
  it('needs capital above zero in cents, and a target percent above zero when the target is on', () => {
    for (const bad of ['', '0', '-5', '1.234', 'abc']) expect(buildRequest(ticketReducer(base, { kind: 'capital', text: bad }), option).ok).toBe(false)
    for (const bad of ['', '0', '-1', 'x', '501']) expect(buildRequest(ticketReducer(base, { kind: 'targetPct', text: bad }), option).ok).toBe(false)
    expect(buildRequest(ticketReducer(ticketReducer(base, { kind: 'targetPct', text: 'x' }), { kind: 'target', on: false }), option)).toMatchObject({ ok: true, request: { target: { enabled: false, pct: 0 } } })
  })
  it('refuses an entry price the contract does not offer', () => {
    expect(buildRequest(ticketReducer(base, { kind: 'entry', entry: 'D15' }), option).ok).toBe(false)
  })
  it('keeps the same choices when only the price moves by itself, and changes them for every change the owner makes', () => {
    const choices = (t = base, o = option, broker = 'ibkr'): string | null => { const b = buildRequest(t, o, broker); return b.ok ? b.choices : null }
    const moved = { ...option, bid: 2.15, ask: 2.25, mid: 2.2, entry_prices: option.entry_prices.map((e) => ({ ...e, price: e.price + 0.15 })) }
    expect(choices(base, moved)).toBe(choices())
    const changes = [
      { kind: 'entry', entry: 'MID' }, { kind: 'custom', text: '2.1' }, { kind: 'type', type: 'MKT' }, { kind: 'qtyMode', mode: 'MAN' },
      { kind: 'capital', text: '4000' }, { kind: 'targetPct', text: '10' }, { kind: 'targetUsd', text: '500' }, { kind: 'target', on: false },
    ] as const
    for (const change of changes) expect(choices(ticketReducer(base, change))).not.toBe(choices())
    expect(choices(ticketReducer(base, { kind: 'custom', text: '2.15' }))).not.toBe(choices(ticketReducer(base, { kind: 'custom', text: '2.1' })))
    expect(choices(base, { ...option, contract_id: 'SPXW:SPX:20261112:5955:C' })).not.toBe(choices())
    expect(choices(base, option, 'tastytrade')).not.toBe(choices())
  })
  it('compares two requests field by field', () => {
    const a = buildRequest(base, option)
    const b = buildRequest(ticketReducer(base, { kind: 'capital', text: '4000' }), option)
    expect(sameRequest(a.ok ? a.request : null, a.ok ? a.request : null)).toBe(true)
    expect(sameRequest(a.ok ? a.request : null, b.ok ? b.request : null)).toBe(false)
    expect(sameRequest(null, null)).toBe(false)
  })
})
