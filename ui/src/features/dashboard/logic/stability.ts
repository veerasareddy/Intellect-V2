// The slot count flickers by a few on every tick. Show the highest recent value, and only let it
// fall after it has stayed lower for HOLD_MS, so the number does not jitter.
export interface StableValue {
  readonly value: number
  readonly since: number
}

export const HOLD_MS = 5000

export function stabilise(previous: StableValue | null, current: number, nowMs: number): StableValue {
  if (!previous || current >= previous.value) return { value: current, since: nowMs }
  return nowMs - previous.since > HOLD_MS ? { value: current, since: nowMs } : previous
}
