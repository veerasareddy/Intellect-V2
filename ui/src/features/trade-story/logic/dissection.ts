import type { Step as StoryStep } from '../story/view'
export type DetailMode = 'all' | 'key'
export interface ShownStep { readonly step: StoryStep; readonly gapMs: number; readonly startsPhase: boolean }
const ms = (step: StoryStep): number => Date.parse(step.ts)
/** Every step, or only the ones that decide something: bookkeeping (order-state hops, ledger postings) is left out. */
export const stepsFor = (steps: readonly StoryStep[], mode: DetailMode): readonly StoryStep[] => (mode === 'all' ? steps : steps.filter((s) => !s.bookkeeping))
/** Each step with the gap from the step shown before it, and whether it opens a new phase. The gap is never negative. */
export function withGaps(steps: readonly StoryStep[]): readonly ShownStep[] {
  return steps.map((step, i) => {
    const before = steps[i - 1]
    return { step, gapMs: before ? Math.max(0, ms(step) - ms(before)) : 0, startsPhase: before?.phase !== step.phase }
  })
}
/** From the first step to the last. */
export function spanMs(steps: readonly StoryStep[]): number {
  if (steps.length === 0) return 0
  const times = steps.map(ms)
  return Math.max(...times) - Math.min(...times)
}
