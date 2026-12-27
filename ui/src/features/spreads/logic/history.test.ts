import { describe, expect, it } from 'vitest'
import type { SpreadHistoryRow } from '@/data/spreads'
import { filterHistory, historyCsv, historyHtml, isBooked, legText, NO_FILTER, optionsOf, pageOf } from './history'
const row = (id: string, over: Partial<SpreadHistoryRow> = {}): SpreadHistoryRow => ({
  trade_id: id, symbol: 'SPX', currency: 'USD', structure: 'CREDIT_SPREAD', structure_label: 'Credit spread', qty: 2, credit: true, direction: 'BULLISH', width: 5, risk: 880,
  legs: [{ short: 'S5940P', label: 'SPX 5940 P', side: 'SELL', right: 'P', strike: 5940, qty: 2, fill_in: 2.55, fill_out: 1.1 }, { short: 'B5935P', label: 'SPX 5935 P', side: 'BUY', right: 'P', strike: 5935, qty: 2, fill_in: 1.65, fill_out: null }],
  entry_net: 0.9, close_net: 0.45, gross: 90, fees: 2, net: 88, return_pct: 10, credit_captured_pct: 50, held_s: 600, venue: 'IBKR', exit_reason: 'SPREAD_TAKE_PROFIT', closed_at: '2026-12-01T15:00:00.000Z',
  receipt_status: 'FINAL', wealth_plan: null, book: 'PAPER', ...over,
})
const rows = [row('S1'), row('S2', { net: -40, direction: 'BEARISH', symbol: 'SPY', exit_reason: 'SPREAD_STOP_LOSS' }), row('S3', { book: 'DRY' }), row('S4', { receipt_status: 'PROVISIONAL' })]
describe('closed spreads as a list', () => {
  it('counts only a final receipt that was not a dry run as booked', () => {
    expect(rows.map(isBooked)).toEqual([true, true, false, false])
  })
  it('narrows by symbol, direction, exit and result, and "not booked" names the dry runs and provisional receipts', () => {
    expect(filterHistory(rows, NO_FILTER)).toHaveLength(4)
    expect(filterHistory(rows, { ...NO_FILTER, symbol: 'SPY' }).map((h) => h.trade_id)).toEqual(['S2'])
    expect(filterHistory(rows, { ...NO_FILTER, direction: 'BULLISH' }).map((h) => h.trade_id)).toEqual(['S1', 'S3', 'S4'])
    expect(filterHistory(rows, { ...NO_FILTER, exit: 'SPREAD_STOP_LOSS' }).map((h) => h.trade_id)).toEqual(['S2'])
    expect(filterHistory(rows, { ...NO_FILTER, result: 'wins' }).map((h) => h.trade_id)).toEqual(['S1'])
    expect(filterHistory(rows, { ...NO_FILTER, result: 'losses' }).map((h) => h.trade_id)).toEqual(['S2'])
    expect(filterHistory(rows, { ...NO_FILTER, result: 'unbooked' }).map((h) => h.trade_id)).toEqual(['S3', 'S4'])
  })
  it('offers the symbols and exits that exist', () => {
    expect(optionsOf(rows, NO_FILTER)).toEqual({ symbols: ['SPX', 'SPY'], exits: ['SPREAD_STOP_LOSS', 'SPREAD_TAKE_PROFIT'] })
  })
  it('keeps what is chosen in its list when no row has it any more', () => {
    const chosen = { ...NO_FILTER, symbol: 'QQQ', exit: 'SPREAD_EOD' }
    expect(optionsOf([row('S1')], chosen)).toEqual({ symbols: ['QQQ', 'SPX'], exits: ['SPREAD_EOD', 'SPREAD_TAKE_PROFIT'] })
  })
  it('pages a list and keeps the page inside what exists', () => {
    const many = Array.from({ length: 25 }, (_, i) => i)
    expect(pageOf(many, 0, 10)).toMatchObject({ page: 0, pages: 3, rows: many.slice(0, 10) })
    expect(pageOf(many, 2, 10).rows).toHaveLength(5)
    expect(pageOf(many, 9, 10).page).toBe(2)
    expect(pageOf([], 0, 10)).toEqual({ rows: [], page: 0, pages: 1 })
  })
  it('writes each leg with its fill in and out, and a dash for a fill the engine did not have', () => {
    const [first, second] = row('S1').legs
    if (first === undefined || second === undefined) throw new Error('the fixture has two legs')
    expect(legText(first)).toBe('S5940P 2.55→1.10')
    expect(legText(second)).toBe('B5935P 1.65→—')
  })
  it('exports the filtered rows as CSV and as a page of its own, with text made safe', () => {
    const csv = historyCsv(rows.slice(0, 2))
    expect(csv.split('\r\n')).toHaveLength(4)
    expect(csv).toContain('S5940P 2.55→1.10 | B5935P 1.65→—')
    const html = historyHtml([row('S1', { structure_label: '<b>x</b>' })], 'Spreads <history>', 'Made 2026-12-01')
    expect(html).toContain('&lt;b&gt;x&lt;/b&gt;')
    expect(html).toContain('Spreads &lt;history&gt;')
    expect(html).not.toContain('<script')
  })
})
