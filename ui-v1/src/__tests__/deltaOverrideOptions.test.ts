/**
 * Tests for the Strike → Delta Override option list.
 *
 * THE BUG
 * -------
 * The select had a hardcoded list of seven presets:
 *   0.15 0.20 0.25 0.30 0.35 0.40 0.50
 *
 * `es_5pt_sniper_call` stores `strategy_custom.strike.delta_override: 0.28`, and
 * `GET /api/config/veera-strategies` returns it correctly (verified against the
 * running backend, 2026-08-28). But no option matched, so the controlled
 * `<select>` could not represent the value it was handed and the operator saw
 * "Session-based" — the exact opposite of what was in force.
 *
 * That strategy's own note field reads "Delta 0.35 -> 0.28", so the value was
 * set deliberately. The runtime always used 0.28 (DeltaStrikePicker); only the
 * display was wrong. This is the inverse of every other defect in this audit:
 * elsewhere the config was ignored, here the config was honoured and the UI
 * denied it.
 *
 * CONTRACT: whatever is stored must be selectable.
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'

import { deltaOverrideOptions, DELTA_OVERRIDE_PRESETS } from '../components/config/ConfigPage'

const values = (cur: number | null | undefined) => deltaOverrideOptions(cur).map(o => o.value)

describe('deltaOverrideOptions — the reported bug', () => {
  it('0.28 is selectable, so the UI can show the stored value', () => {
    expect(values(0.28)).toContain('0.28')
  })

  it('0.28 is labelled as custom so it is obvious it is not a preset', () => {
    const opt = deltaOverrideOptions(0.28).find(o => o.value === '0.28')
    expect(opt?.label).toContain('custom')
    expect(opt?.label).toContain('in force')
  })

  it('the off-preset option sorts directly after Session-based', () => {
    // It must be visible without scrolling past the presets.
    expect(values(0.28).slice(0, 2)).toEqual(['', '0.28'])
  })
})

describe('deltaOverrideOptions — unchanged behaviour for the normal cases', () => {
  it('null means session-based and adds no custom option', () => {
    expect(values(null)).toEqual(['', ...DELTA_OVERRIDE_PRESETS.map(([v]) => v)])
  })

  it('undefined behaves like null', () => {
    expect(values(undefined)).toEqual(values(null))
  })

  it('every preset renders exactly once and is not duplicated as custom', () => {
    for (const [v] of DELTA_OVERRIDE_PRESETS) {
      const vs = values(Number(v))
      expect(vs.filter(x => x === v)).toHaveLength(1)
      expect(vs).toEqual(values(null))
    }
  })

  it('a stored 0.2 matches the 0.20 preset numerically, not as a string', () => {
    // String comparison would call 0.2 "custom" and show a duplicate entry.
    expect(values(0.2)).toEqual(values(null))
    expect(deltaOverrideOptions(0.2).some(o => o.label.includes('custom'))).toBe(false)
  })

  it('presets keep their documented order', () => {
    expect(DELTA_OVERRIDE_PRESETS.map(([v]) => v)).toEqual([
      '0.15', '0.20', '0.25', '0.30', '0.35', '0.40', '0.50',
    ])
  })
})

describe('deltaOverrideOptions — property: the stored value is always selectable', () => {
  it('any finite delta appears in the option list', () => {
    fc.assert(
      fc.property(fc.double({ min: 0.01, max: 0.99, noNaN: true }), d => {
        const vs = values(d)
        expect(vs).toContain(String(d))
      }),
      { numRuns: 300 },
    )
  })

  it('no option list ever contains a duplicate value', () => {
    fc.assert(
      fc.property(fc.double({ min: 0.01, max: 0.99, noNaN: true }), d => {
        const vs = values(d)
        expect(new Set(vs).size).toBe(vs.length)
      }),
      { numRuns: 300 },
    )
  })

  it('a non-finite stored value degrades to session-based instead of crashing', () => {
    for (const junk of [NaN, Infinity, -Infinity] as number[]) {
      expect(() => values(junk)).not.toThrow()
      expect(values(junk)).toEqual(values(null))
    }
  })
})
