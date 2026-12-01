/** How long a position was held: "2m 5s" under an hour, "1h 4m 9s" above. Unknown or negative is "—". */
export function formatHold(seconds: number | null | undefined): string {
  if (seconds == null || seconds < 0) return '—'
  const total = Math.round(seconds)
  const h = Math.floor(total / 3600)
  const m = Math.floor((total % 3600) / 60)
  const s = total % 60
  return h > 0 ? `${String(h)}h ${String(m)}m ${String(s)}s` : `${String(m)}m ${String(s)}s`
}
