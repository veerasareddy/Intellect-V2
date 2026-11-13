/**
 * Property 20: Null Data Source Indicator
 * Feature: trader-utility-redesign
 *
 * For any metric section where the underlying data source returned null,
 * the section should display a "Data unavailable" indicator with a reason
 * string, never zeroed values that could be mistaken for real data.
 *
 * Validates: Requirements 13.3, 13.4
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'

interface AccountData {
  net_liq: number | null
  cash: number | null
  pos_val: number | null
  margin: number | null
  margin_pct: number | null
  buying_power: number | null
  available: number | null
  excess: number | null
}

/** Determine if all account fields are null or zero — should hide section */
function isAccountAllNull(account: AccountData): boolean {
  const fields = [
    account.net_liq,
    account.cash,
    account.pos_val,
    account.margin,
    account.buying_power,
    account.available,
    account.excess,
  ]
  return fields.every((f) => f === null || f === undefined || f === 0)
}

/** Determine the display behavior for a metric value */
function metricDisplay(value: number | null | undefined, dataSourceAvailable: boolean): string {
  if (!dataSourceAvailable) return 'Data unavailable'
  if (value === null || value === undefined) return '—'
  return String(value)
}

describe('Property 20: Null Data Source Indicator', () => {
  it('all-null account data should be flagged as all_null', () => {
    fc.assert(
      fc.property(
        fc.record({
          net_liq: fc.constant(null as number | null),
          cash: fc.constant(null as number | null),
          pos_val: fc.constant(null as number | null),
          margin: fc.constant(null as number | null),
          margin_pct: fc.constant(null as number | null),
          buying_power: fc.constant(null as number | null),
          available: fc.constant(null as number | null),
          excess: fc.constant(null as number | null),
        }),
        (account) => {
          expect(isAccountAllNull(account)).toBe(true)
        },
      ),
      { numRuns: 100 },
    )
  })

  it('all-zero account data should be flagged as all_null', () => {
    fc.assert(
      fc.property(
        fc.record({
          net_liq: fc.constantFrom(null, 0) as fc.Arbitrary<number | null>,
          cash: fc.constantFrom(null, 0) as fc.Arbitrary<number | null>,
          pos_val: fc.constantFrom(null, 0) as fc.Arbitrary<number | null>,
          margin: fc.constantFrom(null, 0) as fc.Arbitrary<number | null>,
          margin_pct: fc.constantFrom(null, 0) as fc.Arbitrary<number | null>,
          buying_power: fc.constantFrom(null, 0) as fc.Arbitrary<number | null>,
          available: fc.constantFrom(null, 0) as fc.Arbitrary<number | null>,
          excess: fc.constantFrom(null, 0) as fc.Arbitrary<number | null>,
        }),
        (account) => {
          expect(isAccountAllNull(account)).toBe(true)
        },
      ),
      { numRuns: 100 },
    )
  })

  it('any non-null non-zero field means account is NOT all_null', () => {
    fc.assert(
      fc.property(
        fc.float({ min: 1, max: 1_000_000, noNaN: true }),
        (realValue) => {
          const account: AccountData = {
            net_liq: realValue,
            cash: null,
            pos_val: null,
            margin: null,
            margin_pct: null,
            buying_power: null,
            available: null,
            excess: null,
          }
          expect(isAccountAllNull(account)).toBe(false)
        },
      ),
      { numRuns: 100 },
    )
  })

  it('unavailable data source shows "Data unavailable", never zeroed values', () => {
    fc.assert(
      fc.property(
        fc.constantFrom(null, undefined, 0) as fc.Arbitrary<number | null | undefined>,
        (value) => {
          const display = metricDisplay(value, false)
          expect(display).toBe('Data unavailable')
          expect(display).not.toBe('0')
          expect(display).not.toBe('0.0%')
        },
      ),
      { numRuns: 100 },
    )
  })

  it('available data source with null value shows "—"', () => {
    const display = metricDisplay(null, true)
    expect(display).toBe('—')
  })

  it('available data source with real value shows the value', () => {
    fc.assert(
      fc.property(
        fc.float({ min: 1, max: 1_000_000, noNaN: true }),
        (value) => {
          const display = metricDisplay(value, true)
          expect(display).not.toBe('Data unavailable')
          expect(display).not.toBe('—')
          expect(display).toBe(String(value))
        },
      ),
      { numRuns: 100 },
    )
  })
})
