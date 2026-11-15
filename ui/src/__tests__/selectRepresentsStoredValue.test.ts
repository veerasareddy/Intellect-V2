/**
 * A `<select>` must be able to represent the value it is given.
 *
 * THE DEFECT CLASS
 * ----------------
 * A controlled `<select>` whose `value` matches no `<option>` cannot display that
 * value. The browser falls back to the first option, silently — no error, no
 * visual cue — so the control shows something the operator never chose.
 *
 * Found twice in ConfigPage, both against live config on 2026-08-28:
 *
 *   Delta Override  presets 0.15..0.50; es_5pt_sniper_call stores 0.28
 *                   -> displayed "Session-based", the exact opposite of a
 *                      fixed delta being in force.
 *
 *   Priority        presets [1,5,10,20,30,40,50,60,70,80,90,99]; 13 of 22
 *                   strategies store a value outside it
 *                   (4, 8, 9, 15, 16, 21, 21, 22, 23, 23, 24, 100, 101)
 *                   -> ALL rendered "P1".
 *
 * The priority case is the more damaging. Priority decides evaluation order —
 * "first enabled lane by priority wins, lower number = evaluated first" — so
 * `rapid_tester` at 100 appeared to be the FIRST strategy evaluated when it is
 * the last, and eleven strategies appeared to tie at P1. The operator could not
 * read the real order off the screen at all.
 *
 * Neither case loses data: the draft keeps the real number until the operator
 * changes it. Both mislead the human.
 *
 * `optionsIncludingStored` is the single implementation of the rule. These tests
 * pin the rule, then pin each of the two live instances against it.
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'

import {
  optionsIncludingStored,
  priorityOptions,
  PRIORITY_PRESETS,
  deltaOverrideOptions,
  DELTA_OVERRIDE_PRESETS,
} from '../components/config/ConfigPage'

const vals = (o: Array<{ value: string }>) => o.map(x => x.value)

describe('optionsIncludingStored — the rule itself', () => {
  const presets = [['10', 'ten'], ['20', 'twenty']] as const

  it('injects a stored value that is not a preset', () => {
    expect(vals(optionsIncludingStored(presets, 15, r => `x${r}`))).toEqual(['15', '10', '20'])
  })

  it('does not duplicate a stored value that IS a preset', () => {
    expect(vals(optionsIncludingStored(presets, 20, r => `x${r}`))).toEqual(['10', '20'])
  })

  it('matches presets numerically, not as strings', () => {
    // '20' vs 20 vs 20.0 are the same value; a string compare would inject a dupe.
    for (const v of [20, '20', 20.0] as Array<string | number>) {
      expect(vals(optionsIncludingStored(presets, v, r => `x${r}`))).toEqual(['10', '20'])
    }
  })

  it('places the injected value first so it is visible without scrolling', () => {
    const o = optionsIncludingStored(presets, 15, r => `x${r}`)
    expect(o[0].value).toBe('15')
  })

  it('places the injected value after a leading option when one is given', () => {
    const o = optionsIncludingStored(presets, 15, r => `x${r}`, { value: '', label: 'none' })
    expect(vals(o)).toEqual(['', '15', '10', '20'])
  })

  it('injects nothing for blank or non-finite values', () => {
    for (const v of [null, undefined, '', NaN, Infinity] as Array<any>) {
      expect(vals(optionsIncludingStored(presets, v, r => `x${r}`))).toEqual(['10', '20'])
    }
  })

  it('never produces a duplicate value', () => {
    fc.assert(
      fc.property(fc.integer({ min: -500, max: 500 }), v => {
        const got = vals(optionsIncludingStored(presets, v, r => `x${r}`))
        expect(new Set(got).size).toBe(got.length)
      }),
      { numRuns: 300 },
    )
  })
})

describe('priorityOptions — the 13 live strategies that displayed P1', () => {
  it.each([
    [4, 'es_5pt_sniper_call'],
    [8, 'es_8pt_sniper_call'],
    [9, 'es_8pt_sniper_put'],
    [16, 'sft_first_candle'],
    [21, 'sf_daily_candle_scalp / spx_ha_reversal'],
    [22, 'spx_9_20_ema_cross'],
    [23, 'spx_9ema_separator / spx_10m_trend_dip'],
    [24, 'sf_break_retest'],
    [100, 'rapid_tester'],
    [101, 'nq_sr_zone'],
  ])('priority %d (%s) is selectable and labelled correctly', (p, _who) => {
    const o = priorityOptions(p as number)
    expect(vals(o)).toContain(String(p))
    expect(o.find(x => x.value === String(p))!.label).toBe(`P${p}`)
  })

  it('rapid_tester at 100 is NOT shown as P1', () => {
    const o = priorityOptions(100)
    expect(o[0].value).toBe('100')
    expect(o[0].label).toBe('P100')
  })

  it('a preset priority renders exactly the preset list', () => {
    for (const [v] of PRIORITY_PRESETS) {
      expect(vals(priorityOptions(Number(v)))).toEqual(PRIORITY_PRESETS.map(([x]) => x))
    }
  })

  it('the preset list keeps its documented order — lower is evaluated first', () => {
    const nums = PRIORITY_PRESETS.map(([v]) => Number(v))
    expect([...nums].sort((a, b) => a - b)).toEqual(nums)
  })

  it('any stored priority is selectable', () => {
    fc.assert(
      fc.property(fc.integer({ min: 1, max: 999 }), p => {
        expect(vals(priorityOptions(p))).toContain(String(p))
      }),
      { numRuns: 400 },
    )
  })
})

describe('deltaOverrideOptions — still correct after sharing the helper', () => {
  it('0.28 remains selectable and labelled as in force', () => {
    const o = deltaOverrideOptions(0.28)
    expect(vals(o).slice(0, 2)).toEqual(['', '0.28'])
    expect(o[1].label).toContain('in force')
  })

  it('null still means session-based with no injected option', () => {
    expect(vals(deltaOverrideOptions(null)))
      .toEqual(['', ...DELTA_OVERRIDE_PRESETS.map(([v]) => v)])
  })

  it('a stored 0.2 still matches the 0.20 preset', () => {
    expect(vals(deltaOverrideOptions(0.2))).toEqual(vals(deltaOverrideOptions(null)))
  })
})
