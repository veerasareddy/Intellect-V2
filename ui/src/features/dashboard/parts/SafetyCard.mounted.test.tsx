// @vitest-environment jsdom
// The safety card says the engine's state as it is, and never shows an unprotected position as safe.
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it } from 'vitest'
import type { Safety, Today } from '@/contract/types'
import { SafetyCard } from './SafetyCard'
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
const ends: (() => void)[] = []
afterEach(() => { ends.splice(0).forEach((end) => { end() }) })
function shown(safety: Safety | null, today: Today | null): string {
  const view = document.body.appendChild(document.createElement('div'))
  const root = createRoot(view)
  ends.push(() => { act(() => { root.unmount() }); view.remove() })
  act(() => { root.render(<SafetyCard safety={safety} today={today} />) })
  return view.textContent
}
const NORMAL: Safety = { state: 'NORMAL', blocks: [], halt: null }
const today = (open: number, covered: number): Today => ({ net_pnl: null, open_positions: open, protected_positions: covered, working_orders: 0 })
describe('the safety card', () => {
  it('takes a state the engine has not said as not safe', () => {
    expect(shown(null, null)).toContain('NOT KNOWN')
    expect(shown(null, null)).toContain('Take it as not safe.')
  })
  it('says in NORMAL too that a position without protection is not safe', () => {
    const text = shown(NORMAL, today(2, 1))
    expect(text).toContain('NORMAL')
    expect(text).toContain('1 of 2 open positions are protected. A position without protection is not safe.')
    expect(shown(NORMAL, null)).toContain('Whether every open position is protected is not known.')
    expect(shown(NORMAL, today(2, 2))).toContain('Every open position is protected (2).')
  })
  it('names each block with its scope and reason, in the engine’s words', () => {
    const text = shown({ state: 'DEGRADED', halt: null, blocks: [{ scope: 'INSTRUMENT', key: 'SPX', reason_code: 'FEED_STALE', message: 'The SPX feed is stale.' }] }, today(0, 0))
    expect(text).toContain('DEGRADED')
    expect(text).toContain('SPX The SPX feed is stale. FEED_STALE')
  })
})
