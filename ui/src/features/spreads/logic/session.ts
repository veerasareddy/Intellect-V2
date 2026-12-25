/** Time left in the session as "5h 09m", "42m 10s" or "closed". */
export function sessionLeft(seconds: number): string {
  if (seconds <= 0) return 'closed'
  const h = Math.floor(seconds / 3600), m = Math.floor((seconds % 3600) / 60), s = seconds % 60
  const two = (n: number): string => String(n).padStart(2, '0')
  return h > 0 ? `${String(h)}h ${two(m)}m` : `${String(m)}m ${two(s)}s`
}
