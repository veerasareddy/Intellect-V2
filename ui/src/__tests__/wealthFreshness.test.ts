/**
 * Wealth page freshness badge — no false alarms, no hidden stalls.
 *
 * Incident 2026-10-27: "Wealth 🔴 STALE" showed for ~30 s of every minute on a
 * healthy system. The producer republishes every 60 s; the page had its own
 * 5/30/120 s thresholds (and the backend a different 30/120). The page now
 * applies the backend's thresholds (stale_after_sec / offline_after_sec,
 * derived from the publish interval) on its own clock.
 */
import { describe, it, expect } from 'vitest'
import * as fs from 'fs'
import * as path from 'path'

const load = () => import('../components/wealth/wealthFreshness')

const NOW = Date.parse('2026-10-27T17:30:00Z')
const at = (ageSec: number) => new Date(NOW - ageSec * 1000).toISOString()
const live = { status: 'live', stale_after_sec: 120, offline_after_sec: 300 }

describe('wealthFreshness', () => {
  it('a snapshot younger than the stale threshold is LIVE (no DELAYED/STALE flicker)', async () => {
    const { wealthFreshness } = await load()
    for (const age of [0, 4, 31, 59, 65, 119]) {
      const f = wealthFreshness(at(age), NOW, live)
      expect(f.state, `age ${age}s`).toBe('live')
      expect(f.label).toBe('🟢 LIVE')
    }
  })

  it('still reports a real stall', async () => {
    const { wealthFreshness } = await load()
    expect(wealthFreshness(at(121), NOW, live).state).toBe('stale')
    expect(wealthFreshness(at(121), NOW, live).label).toBe('🔴 STALE')
    expect(wealthFreshness(at(301), NOW, live).state).toBe('offline')
  })

  it('never shows LIVE without evidence', async () => {
    const { wealthFreshness } = await load()
    expect(wealthFreshness(null, NOW, live).state).toBe('offline')
    // Backend says the runtime is down / degraded: that wins over a young timestamp.
    expect(wealthFreshness(at(1), NOW, { ...live, status: 'offline' }).state).toBe('offline')
    expect(wealthFreshness(at(1), NOW, { ...live, status: 'degraded' }).state).toBe('offline')
    // Thresholds missing: fall back to the backend's own status, not a private rule.
    expect(wealthFreshness(at(1), NOW, { status: 'stale' }).state).toBe('stale')
  })
})

describe('WealthPage keeps no private freshness thresholds', () => {
  it('uses wealthFreshness for both the label and the chip tone', () => {
    const src = fs.readFileSync(path.resolve(__dirname, '../pages/WealthPage.tsx'), 'utf8')
    expect(src).not.toContain('function freshnessIndicator')
    expect(src).not.toContain("'🟡 DELAYED'")
    expect(src).toContain('wealthFreshness(')
  })
})
