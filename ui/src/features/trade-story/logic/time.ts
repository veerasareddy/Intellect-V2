/** 5m 03s, 38s, 2h 05m. */
export function formatElapsed(totalSeconds: number): string {
  const sec = Math.max(0, Math.floor(totalSeconds))
  if (sec < 60) return `${String(sec)}s`
  const min = Math.floor(sec / 60)
  if (min < 60) return `${String(min)}m ${String(sec % 60).padStart(2, '0')}s`
  return `${String(Math.floor(min / 60))}h ${String(min % 60).padStart(2, '0')}m`
}
/** Fresh trades read calm, long-running ones read urgent. */
export function elapsedTone(totalSeconds: number): 'good' | 'warn' | 'bad' {
  if (totalSeconds < 60) return 'good'
  return totalSeconds < 300 ? 'warn' : 'bad'
}
/** 11m, 3h, 2d. An instant in the future reads "now". */
export function timeAgo(thenMs: number, nowMs: number): string {
  const sec = Math.floor((nowMs - thenMs) / 1000)
  if (sec < 0) return 'now'
  if (sec < 60) return `${String(sec)}s`
  const min = Math.floor(sec / 60)
  if (min < 60) return `${String(min)}m`
  const hr = Math.floor(min / 60)
  return hr < 24 ? `${String(hr)}h` : `${String(Math.floor(hr / 24))}d`
}
