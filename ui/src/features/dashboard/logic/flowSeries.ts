import type { FlowPoint } from '@/data/flow'

export const MAX_SAMPLES = 300

/** Adds a point, replacing the last one when it has the same timestamp, and keeps the newest 300. */
export function appendPoint(history: readonly FlowPoint[], point: FlowPoint): FlowPoint[] {
  const last = history[history.length - 1]
  const merged = last?.ts === point.ts ? [...history.slice(0, -1), point] : [...history, point]
  return merged.slice(-MAX_SAMPLES)
}
