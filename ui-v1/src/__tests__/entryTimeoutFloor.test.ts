/**
 * The Order Timeout control must not accept a value the runtime will not honour.
 *
 * THE DEFECT
 * ----------
 * The input allowed `min={10}` while the V2 fill monitor enforces a hard 300s
 * floor (`_MIN_ORDER_TIMEOUT_S`, v2_execution_engine ~9588): SPX options need
 * time to fill, so nothing may cancel an entry inside 5 minutes.
 *
 * Measured against live config 2026-08-28 — 14 of 22 strategies configure a
 * value below the floor and every one is actually running at 300s:
 *
 *   rapid_tester 90    sf_break_retest 120
 *   sf_daily_candle_scalp 120   sft_first_candle 180
 *   spx_9_20_ema_cross 60   spx_10m_trend_dip 60
 *   spx_sr_zone 180   nq_sr_zone 180   es_8pt_sniper_put 180
 *   es_8pt_sniper_call 90   es_one_box_scalper 90
 *
 * Meanwhile the four strategies set to 600s ARE honoured. Same field, honoured or
 * ignored depending on the value, with the UI showing the ignored number either
 * way. That is the "works for one strategy and not another" class of defect.
 *
 * The floor is NOT removed — 14 strategies would start cancelling entries in
 * 60-180s, which is a live behaviour change nobody asked for. Instead the control
 * stops lying: it refuses new values below the floor and, for values already
 * stored, states what is actually in force.
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'

import { entryTimeoutNotice, ENTRY_TIMEOUT_FLOOR_S } from '../components/config/ConfigPage'

describe('ENTRY_TIMEOUT_FLOOR_S', () => {
  it('matches the backend _MIN_ORDER_TIMEOUT_S', () => {
    // If the backend floor moves, this must move with it or the UI resumes lying.
    expect(ENTRY_TIMEOUT_FLOOR_S).toBe(300)
  })
})

describe('entryTimeoutNotice — the live values that were silently replaced', () => {
  it.each([90, 180, 120, 60])('warns for %ds, which is below the floor', v => {
    const n = entryTimeoutNotice(v)
    expect(n).not.toBeNull()
    expect(n).toContain(String(v))
    expect(n).toContain('300')
    expect(n).toContain('in force')
  })

  it('stays silent for 600s, which is honoured as typed', () => {
    expect(entryTimeoutNotice(600)).toBeNull()
  })

  it('stays silent exactly AT the floor', () => {
    expect(entryTimeoutNotice(300)).toBeNull()
  })

  it('warns just below the floor', () => {
    expect(entryTimeoutNotice(299)).not.toBeNull()
  })

  it('says nothing when the field is unset — global applies, not a lie', () => {
    expect(entryTimeoutNotice(null)).toBeNull()
    expect(entryTimeoutNotice(undefined)).toBeNull()
  })

  it('does not crash or warn on a non-finite stored value', () => {
    for (const junk of [NaN, Infinity, -Infinity] as number[]) {
      expect(() => entryTimeoutNotice(junk)).not.toThrow()
      expect(entryTimeoutNotice(junk)).toBeNull()
    }
  })
})

describe('entryTimeoutNotice — property', () => {
  it('warns for exactly the values the runtime would clamp, and no others', () => {
    fc.assert(
      fc.property(fc.integer({ min: 1, max: 3600 }), v => {
        const warned = entryTimeoutNotice(v) !== null
        const wouldClamp = v < ENTRY_TIMEOUT_FLOOR_S
        expect(warned).toBe(wouldClamp)
      }),
      { numRuns: 400 },
    )
  })

  it('the notice always names both the configured value and the effective one', () => {
    fc.assert(
      fc.property(fc.integer({ min: 1, max: ENTRY_TIMEOUT_FLOOR_S - 1 }), v => {
        const n = entryTimeoutNotice(v)!
        expect(n).toContain(String(v))
        expect(n).toContain(String(ENTRY_TIMEOUT_FLOOR_S))
      }),
      { numRuns: 200 },
    )
  })
})
