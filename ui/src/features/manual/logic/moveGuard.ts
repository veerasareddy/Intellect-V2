/** True when the price moved by more than one tick between two looks at it. A move of exactly one tick is allowed. */
export function movedMoreThanOneTick(before: number, now: number, tick: number): boolean {
  if (!(tick > 0)) return before !== now
  return Math.round((Math.abs(now - before) / tick) * 1_000_000) / 1_000_000 > 1
}
