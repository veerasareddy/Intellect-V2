/** Time left in the session: "Closed", "3h 12m", "12m 05s" or "45s". */
export function timeToClose(seconds: number, marketOpen: boolean): string {
  if (!marketOpen || seconds <= 0) return 'Closed'
  const h = Math.floor(seconds / 3600)
  const m = Math.floor((seconds % 3600) / 60)
  const s = Math.floor(seconds % 60)
  if (h > 0) return `${String(h)}h ${String(m).padStart(2, '0')}m`
  return m > 0 ? `${String(m)}m ${String(s).padStart(2, '0')}s` : `${String(s)}s`
}
/** A quote's age as V1 coloured it: fresh under 2 s, ageing under 5 s, stale from 5 s. */
export function quoteAge(ms: number): { text: string; tone: 'good' | 'warn' | 'bad' } {
  const sec = ms / 1000
  return { text: sec < 10 ? `${sec.toFixed(1)}s` : `${String(Math.round(sec))}s`, tone: sec < 2 ? 'good' : sec < 5 ? 'warn' : 'bad' }
}
