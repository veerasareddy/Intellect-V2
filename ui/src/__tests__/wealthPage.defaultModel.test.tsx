/**
 * KIRO-07 OPEN-4 — the Wealth page shows the model and environment the
 * backend resolves, and labels sizing vs book capital.
 *
 * Production defects (confirmed in code):
 *  - selectedModel defaulted to 'WM235K' (plus two more 'WM235K' fallbacks),
 *    so the first fetch overrode config_wealth.active_model and the page
 *    showed a plan the operator never selected (or a deleted one);
 *  - the env toggle highlighted (selectedEnv || 'paper'), ignoring the
 *    runtime env, and WS pushes (runtime env only) overwrote a page viewing
 *    the other env;
 *  - the hero "Total Wealth" added floored capital, held and the PLAN's
 *    cum_withdraw — not money. Book capital is current_capital − sizing_credit.
 *
 * vitest runs in node without a DOM: source guard + pure helpers.
 */
import { describe, it, expect } from 'vitest'
import * as fs from 'fs'
import * as path from 'path'

// Loaded lazily so the source guard reports an assertion (not a
// module-resolution error) before the helper module exists.
const loadTargeting = () => import('../components/wealth/wealthTargeting')

function codeOnly(src: string): string {
  return src
    .split('\n')
    .filter(line => {
      const t = line.trim()
      return !(t.startsWith('//') || t.startsWith('*') || t.startsWith('/*'))
    })
    .join('\n')
}

describe('WealthPage source guard', () => {
  it('has no WM235K literal and starts with no model override', () => {
    const src = codeOnly(fs.readFileSync(path.resolve(__dirname, '../pages/WealthPage.tsx'), 'utf8'))
    expect(src, "WealthPage.tsx still hard-codes 'WM235K'").not.toContain('WM235K')
    expect(src).toContain('useState<string | undefined>(undefined)')
    expect(src).not.toMatch(/useState<string \| undefined>\('[^']*'\)/)
    expect(src, 'totalWealth() must be gone').not.toContain('totalWealth(')
  })
})

describe('wealth targeting helpers', () => {
  it('resolves the viewed env and blocks cross-env writes by name', async () => {
    const t = await loadTargeting()
    expect(t.resolveViewedEnv(undefined, 'live')).toBe('live')
    expect(t.resolveViewedEnv('PAPER', 'live')).toBe('paper')
    expect(t.resolveViewedEnv(undefined, undefined)).toBe('paper')
    const reason = t.wealthWriteBlockedReason('paper', 'live')
    expect(reason).toContain('PAPER')
    expect(reason).toContain('LIVE')
    expect(t.wealthWriteBlockedReason('live', 'LIVE')).toBeNull()
    expect(t.shouldApplyWealthPush('paper', 'live')).toBe(false)
    expect(t.shouldApplyWealthPush('live', 'LIVE')).toBe(true)
    expect(t.pushTargetModel(undefined, 'WM232K')).toBe('WM232K')
    expect(t.pushTargetModel('WM231K', 'WM232K')).toBe('WM231K')
    expect(t.pushTargetModel(undefined, undefined)).toBeNull()
  })

  it('separates floored sizing capital from ledger book capital', async () => {
    const { heroCapitals } = await loadTargeting()
    expect(heroCapitals({ current_capital: -5442.19, sizing_credit: 0 }, 2000))
      .toEqual({ sizingCapital: 2000, bookCapital: -5442.19 })
    // Absent sizing_credit is unknown, never 0.
    expect(heroCapitals({ current_capital: -5442.19 }, 2000).bookCapital).toBeNull()
    expect(heroCapitals({ current_capital: -5442.19, sizing_credit: null }, 2000).bookCapital).toBeNull()
    expect(heroCapitals({ current_capital: 11000, sizing_credit: 600 }, 11000))
      .toEqual({ sizingCapital: 11000, bookCapital: 10400 })
  })
})
