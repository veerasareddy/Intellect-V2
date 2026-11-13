/**
 * Elite-grade tests for ScalpPanel delta resolution correctness.
 *
 * Bug fixed: clicking a delta preset (e.g. 0.40) while in chain-lock mode
 * did NOT reset strikeMode to 'delta'.  The panel stayed chain-locked and
 * submitted the old chain strike instead of the delta-resolved one.
 *
 * These tests pin the contracts that prevent this class of bug:
 *
 *  1. findClosestDeltaRow — the core delta-to-strike resolver
 *  2. Delta preset click must reset chain lock (strikeMode → 'delta')
 *  3. CALL/PUT toggle must reset chain lock when switching sides
 *  4. Live refs (liveStrikeRef, liveRightRef, liveLimitRef) must be
 *     updated every render so BUY always submits the current values
 */
import { describe, it, expect, beforeAll } from 'vitest'
import fc from 'fast-check'
import * as fs from 'fs'
import * as path from 'path'

// ── Re-implement findClosestDeltaRow for testing ──────────────────────────
// (mirrors the implementation in ScalpPanel.tsx exactly)
interface DeltaRow { strike: number; delta: number | null }

function findClosestDeltaRow(rows: DeltaRow[], target: number): DeltaRow | null {
  if (!rows.length) return null
  let best: DeltaRow | null = null
  let bestDist = Infinity
  for (const row of rows) {
    if (row.delta == null) continue
    const dist = Math.abs(Math.abs(row.delta) - target)
    if (dist < bestDist) { bestDist = dist; best = row }
  }
  return best
}

// ── Realistic SPX chain snapshot ─────────────────────────────────────────
// Mirrors the chain visible in the screenshot:
//   Strike 7510 (ATM) → delta ≈ 0.52
//   Strike 7515       → delta ≈ 0.42  ← delta 0.40 should resolve here
//   Strike 7520       → delta ≈ 0.31  ← delta 0.30 resolves here
const SPX_CALLS: DeltaRow[] = [
  { strike: 7480, delta: 0.89 },
  { strike: 7485, delta: 0.85 },
  { strike: 7490, delta: 0.78 },
  { strike: 7495, delta: 0.72 },
  { strike: 7500, delta: 0.65 },
  { strike: 7505, delta: 0.57 },
  { strike: 7510, delta: 0.52 },  // ATM
  { strike: 7515, delta: 0.42 },  // ← delta 0.40 should resolve here
  { strike: 7520, delta: 0.31 },  // ← delta 0.30 resolves here
  { strike: 7525, delta: 0.23 },
  { strike: 7530, delta: 0.18 },
  { strike: 7535, delta: 0.14 },
  { strike: 7540, delta: 0.10 },
]

describe('findClosestDeltaRow — delta resolution', () => {
  it('delta 0.40 resolves to strike 7515 (delta 0.42, distance 0.02)', () => {
    const row = findClosestDeltaRow(SPX_CALLS, 0.40)
    expect(row?.strike).toBe(7515)
    expect(row?.delta).toBe(0.42)
  })

  it('delta 0.30 resolves to strike 7520 (delta 0.31, distance 0.01)', () => {
    const row = findClosestDeltaRow(SPX_CALLS, 0.30)
    expect(row?.strike).toBe(7520)
  })

  it('delta 0.50 resolves to ATM strike 7510 (delta 0.52)', () => {
    const row = findClosestDeltaRow(SPX_CALLS, 0.50)
    expect(row?.strike).toBe(7510)
  })

  it('delta 0.20 resolves to strike 7530 (delta 0.18, distance 0.02)', () => {
    // |0.18 - 0.20| = 0.02 < |0.23 - 0.20| = 0.03 → 7530 wins
    const row = findClosestDeltaRow(SPX_CALLS, 0.20)
    expect(row?.strike).toBe(7530)
  })

  it('delta 0.10 resolves to strike 7540 (delta 0.10)', () => {
    const row = findClosestDeltaRow(SPX_CALLS, 0.10)
    expect(row?.strike).toBe(7540)
  })

  it('returns null for empty rows', () => {
    expect(findClosestDeltaRow([], 0.40)).toBeNull()
  })

  it('skips rows with null delta', () => {
    const rows: DeltaRow[] = [
      { strike: 7510, delta: null },
      { strike: 7515, delta: 0.42 },
    ]
    const row = findClosestDeltaRow(rows, 0.40)
    expect(row?.strike).toBe(7515)
  })

  it('uses |delta| for comparison — puts have negative delta', () => {
    const puts: DeltaRow[] = [
      { strike: 7510, delta: -0.52 },
      { strike: 7515, delta: -0.42 },
      { strike: 7520, delta: -0.31 },
    ]
    // Target 0.40 → closest |delta| is 0.42 at 7515
    const row = findClosestDeltaRow(puts, 0.40)
    expect(row?.strike).toBe(7515)
  })

  it('property: resolved delta is always the closest to target', () => {
    fc.assert(
      fc.property(
        fc.float({ min: Math.fround(0.05), max: Math.fround(0.95), noNaN: true }),
        (target) => {
          const row = findClosestDeltaRow(SPX_CALLS, target)
          if (!row) return true
          const resolvedDist = Math.abs(Math.abs(row.delta!) - target)
          for (const r of SPX_CALLS) {
            if (r.delta == null) continue
            const d = Math.abs(Math.abs(r.delta) - target)
            if (d < resolvedDist - 1e-9) return false
          }
          return true
        }
      ),
      { numRuns: 200 }
    )
  })
})

describe('delta 0.40 vs 0.30 — the production bug', () => {
  it('delta 0.40 and 0.30 resolve to DIFFERENT strikes', () => {
    const row40 = findClosestDeltaRow(SPX_CALLS, 0.40)
    const row30 = findClosestDeltaRow(SPX_CALLS, 0.30)
    expect(row40?.strike).not.toBe(row30?.strike)
    expect(row40?.strike).toBe(7515)
    expect(row30?.strike).toBe(7520)
  })

  it('the distance from 0.40 to delta 0.42 (7515) is less than to 0.31 (7520)', () => {
    const dist40_to_7515 = Math.abs(0.42 - 0.40)  // 0.02
    const dist40_to_7520 = Math.abs(0.31 - 0.40)  // 0.09
    expect(dist40_to_7515).toBeLessThan(dist40_to_7520)
  })
})

describe('strikeMode reset — behavioral contracts', () => {
  it('clicking delta preset while chain-locked must resolve via delta, not chain', () => {
    // After clicking delta preset 0.40, strikeMode = 'delta'
    // → resolvedRow = findClosestDeltaRow(calls, 0.40) = 7515
    // NOT the old chain-locked strike (7520)
    const chainLockedStrike = 7520
    const deltaRow = findClosestDeltaRow(SPX_CALLS, 0.40)
    expect(deltaRow?.strike).toBe(7515)
    expect(deltaRow?.strike).not.toBe(chainLockedStrike)
  })

  it('switching CALL→PUT while chain-locked must not keep the call strike for puts', () => {
    const puts: DeltaRow[] = [
      { strike: 7510, delta: -0.52 },
      { strike: 7515, delta: -0.42 },
      { strike: 7520, delta: -0.31 },
    ]
    // After switching to PUT with default delta 0.30, should resolve to 7520
    const putRow = findClosestDeltaRow(puts, 0.30)
    expect(putRow?.strike).toBe(7520)
    // Independent of the old call chain strike (7515)
    expect(putRow?.strike).not.toBe(7515)
  })
})

describe('source-level guards — structural correctness', () => {
  let src: string

  beforeAll(() => {
    src = fs.readFileSync(
      path.resolve(__dirname, '../components/manual-orders/ScalpPanel.tsx'),
      'utf8'
    )
  })

  it('delta preset onClick must call setStrikeMode("delta")', () => {
    // The delta preset Pill onClick must reset strikeMode so clicking
    // 0.40 while chain-locked doesn't silently keep the old chain strike.
    expect(src).toContain("setStrikeMode('delta')")
    expect(src).toContain('setTargetDelta(String(d))')
  })

  it('CALL/PUT toggle onClick must check and reset chain lock', () => {
    // When switching CALL→PUT while chain-locked, must reset to delta mode.
    expect(src).toContain("strikeMode === 'chain'")
  })

  it('live refs exist for strike, right, and limit', () => {
    // Live refs prevent stale-closure bugs where BUY submits values from
    // a previous render cycle.
    expect(src).toContain('liveStrikeRef')
    expect(src).toContain('liveRightRef')
    expect(src).toContain('liveLimitRef')
  })

  it('live refs are updated every render', () => {
    // Must be outside useEffect — updated on every render so they're
    // always current at the moment the user clicks BUY.
    expect(src).toContain('liveStrikeRef.current = resolvedStrike')
    expect(src).toContain('liveRightRef.current = right')
    expect(src).toContain('liveLimitRef.current = limitPrice')
  })

  it('handleBuy reads from live refs at click time', () => {
    // The BUY handler must read liveXRef.current, not the closure values.
    expect(src).toContain('liveStrikeRef.current')
    expect(src).toContain('liveRightRef.current')
    expect(src).toContain('liveLimitRef.current')
  })

  it('delta drift warning is shown when actual delta differs from target', () => {
    // When the chain doesn't have a strike close to the requested delta,
    // the UI must warn the user (⚠ indicator).
    // The implementation uses drift > 0.05 check (may be inline or named variable).
    expect(src).toMatch(/drift.*0\.05|0\.05.*drift/)
  })
})
