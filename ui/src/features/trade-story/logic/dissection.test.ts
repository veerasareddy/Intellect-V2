import { describe, expect, it } from 'vitest'
import type { Step as StoryStep } from '../story/view'
import { spanMs, stepsFor, withGaps } from './dissection'
const step = (n: number, secs: number, phase: string, bookkeeping = false): StoryStep => ({
  n, ts: new Date(Date.UTC(2026, 10, 29, 15, 0, secs)).toISOString(), phase, title: `s${String(n)}`, tone: 'info', bookkeeping, facts: [],
})
const steps = [step(1, 0, 'signal'), step(2, 1, 'gates'), step(3, 1, 'entry', true), step(4, 5, 'entry'), step(5, 65, 'exit')]
describe('dissection', () => {
  it('drops only bookkeeping steps in key mode', () => {
    expect(stepsFor(steps, 'all')).toHaveLength(5)
    expect(stepsFor(steps, 'key').map((s) => s.n)).toEqual([1, 2, 4, 5])
  })
  it('measures the gap from the step shown before, so a hidden step never hides time', () => {
    const shown = withGaps(stepsFor(steps, 'key'))
    expect(shown.map((s) => s.gapMs)).toEqual([0, 1000, 4000, 60_000])
  })
  it('marks where a phase starts', () => {
    expect(withGaps(steps).map((s) => s.startsPhase)).toEqual([true, true, true, false, true])
  })
  it('never reports a negative gap and measures the whole span', () => {
    expect(withGaps([step(1, 10, 'a'), step(2, 5, 'a')])[1]?.gapMs).toBe(0)
    expect(spanMs(steps)).toBe(65_000)
    expect(spanMs([])).toBe(0)
  })
})
