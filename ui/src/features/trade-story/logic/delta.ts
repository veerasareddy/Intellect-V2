/** The gap from the previous step: "+0 ms", "+38 ms", "+1.20 s", "+2m 05s". */
export function formatDelta(input: number): string {
  const ms = Math.round(input)
  if (ms < 1) return '+0 ms'
  if (ms < 1000) return `+${String(ms)} ms`
  if (ms < 60_000) return `+${(ms / 1000).toFixed(2)} s`
  const total = Math.round(ms / 1000)
  const h = Math.floor(total / 3600)
  const m = Math.floor((total % 3600) / 60)
  const s = total % 60
  return h > 0 ? `+${String(h)}h ${String(m).padStart(2, '0')}m` : `+${String(m)}m ${String(s).padStart(2, '0')}s`
}
/** The time between two ISO instants in the same words as a step gap; null when either is missing. */
export function gapBetween(from: string | null, to: string | null): string | null {
  if (from === null || to === null) return null
  const ms = Date.parse(to) - Date.parse(from)
  return Number.isNaN(ms) ? null : formatDelta(Math.max(0, ms))
}
/** From the first step to the last, in the same words. */
export const spanText = (ms: number): string => formatDelta(ms).replace(/^\+/, '')
