/**
 * KIRO-22 — a closed trade must not keep rendering as "⏳ pending".
 *
 * The backend orders the Trade Log as [open trades..., closed trades (newest
 * first, capped at 100)]. When an open trade that is NOT the first row closes,
 * it moves from the open block to the head of the closed block: the array length,
 * the first row and the last row are all unchanged. The old memo key looked at
 * only those, so the page kept showing the stale OPEN / "⏳ pending" / P&L "—"
 * row until something else changed.
 *
 * It was masked on a ledger with >= 100 closed rows (every close shifts the last
 * row out of the 100-cap window) and with one open position at a time (row 0's
 * exit_price changes). It shows up with concurrent positions — typically a manual
 * trade next to a strategy trade — on a ledger with fewer visible closed rows.
 */
import { describe, expect, it } from 'vitest'
import { tradeLogFingerprint, type TradeLogFingerprintRow } from '../utils/tradeLogFingerprint'

const open = (id: string): TradeLogFingerprintRow => ({
  trade_id: id, exit_price: null, pnl: null, pct: null, outcome: 'buy_filled', qty: 2,
})
const closed = (id: string, exit: number, pnl: number): TradeLogFingerprintRow => ({
  trade_id: id, exit_price: exit, pnl, pct: 10, outcome: 'Target', qty: 2,
})

describe('tradeLogFingerprint', () => {
  it('changes when a non-first open trade closes (row moves from open block to closed block)', () => {
    const before = [open('S1STRAT'), open('M2MANUAL'), closed('S0OLD', 3.1, 120)]
    const after = [open('S1STRAT'), closed('M2MANUAL', 5.5, 194.88), closed('S0OLD', 3.1, 120)]
    expect(tradeLogFingerprint(after)).not.toBe(tradeLogFingerprint(before))
  })

  it('changes when a closed row only receives its P&L later (accounting catch-up)', () => {
    const before = [open('S1'), closed('M2', 5.5, 0), closed('S0', 3.1, 120)]
    before[1].pnl = null
    const after = [open('S1'), closed('M2', 5.5, 194.88), closed('S0', 3.1, 120)]
    expect(tradeLogFingerprint(after)).not.toBe(tradeLogFingerprint(before))
  })

  it('is stable when nothing changed (memo still prevents 2s re-render churn)', () => {
    const a = [open('S1'), closed('M2', 5.5, 194.88)]
    const b = [open('S1'), closed('M2', 5.5, 194.88)]
    expect(tradeLogFingerprint(a)).toBe(tradeLogFingerprint(b))
  })
})
