// Translates V2 MockEngine state into the reply shapes the UI expects. This file is the
// written-down contract between the screens and the V2 engine: Phase 2 implements these
// shapes (or moves each page to the V2 contract) and deletes the mock.
import { MockEngine } from '@engine/engine'
import { toPx } from '@engine/contract/money'

const scenario = new URLSearchParams(window.location.search).get('scenario') ?? 'NORMAL_SESSION'
export const engine = new MockEngine({ scenario: scenario as 'NORMAL_SESSION' })
/**
 * The demo book of the UI mock, so a screen shows what a busy desk looks like: two more spreads that open within a few seconds, and two
 * orders resting above the market (a credit above the mid waits), which are what the working-order controls are for. Only the default session.
 */
function seedDemoBook(): void {
  if (scenario !== 'NORMAL_SESSION') return
  engine.creditSpread('SPX', 'C', 2)
  engine.ironCondor('SPX', 3)
  engine.ironCondor('SPX', 4, 'ibkr', 5, toPx(1.2))
  engine.creditSpread('SPX', 'C', 3, 'ibkr', { edge: toPx(0.9) })
}
seedDemoBook()
setInterval(() => engine.tick(500), 500)

/** Simulated exchange time → wall clock, so the UI freshness checks see live data. */
export const real = (simMs: number) => Date.now() - (engine.market.now - simMs)
export const iso = (simMs: number = engine.market.now) => new Date(real(simMs)).toISOString()
/** The date an option expires, as the screens show it: today's New York date. A 0DTE option expires the day it is looked at, and every other time on screen is already moved onto the real clock (`iso`). */
export const expiryToday = (compact: boolean): string => { const d = new Intl.DateTimeFormat('en-CA', { timeZone: 'America/New_York' }).format(new Date(iso())); return compact ? d.replaceAll('-', '') : d }
export const envelope = <T>(data: T) => ({ status: 'live', reason: null, freshness_sec: 0.4, timestamp: iso(), data })
export const ref = (tradeRef: string) => tradeRef.replace(/^T-/, 'S')
/** The most VOG minimum bars any lane asks for: a strike needs that many before anything reads it (REQ-MD-018). */
export const vogMinBars = (): number => Math.max(...['spx_oss_2m', 'es_5pt_scalper'].map((l) => engine.config.num(`lane.${l}.vog.min_bars`)))
