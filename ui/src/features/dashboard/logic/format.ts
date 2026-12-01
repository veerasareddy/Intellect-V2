const two = (n: number): string => String(n).padStart(2, '0')

const toDate = (value: string | null | undefined): Date | null => {
  if (!value) return null
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? null : date
}

/** 1,234.50. A missing value is "—", never zero. */
export function formatPrice(value: number | null | undefined): string {
  if (value == null) return '—'
  return value.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
}

/** HH:MM:SS in local time. */
export function formatClock(value: string | null | undefined): string {
  const date = toDate(value)
  return date ? `${two(date.getHours())}:${two(date.getMinutes())}:${two(date.getSeconds())}` : '—'
}

/** YYYY-MM-DD in local time. */
export function formatDate(value: string | null | undefined): string {
  const date = toDate(value)
  return date ? `${String(date.getFullYear())}-${two(date.getMonth() + 1)}-${two(date.getDate())}` : ''
}

/** HH:MM in local time. */
export function formatMinute(value: string | null | undefined): string {
  const date = toDate(value)
  return date ? `${two(date.getHours())}:${two(date.getMinutes())}` : ''
}

/** PAPER, LIVE, or the raw value upper-cased. */
export function environmentLabel(environment: string | null | undefined): string {
  if (!environment) return 'PAPER'
  const upper = environment.toUpperCase()
  if (upper.startsWith('PAPER')) return 'PAPER'
  if (upper.startsWith('LIVE')) return 'LIVE'
  return upper
}

/** 45s, 12m, 3h 20m. Used for uptime. */
export function formatUptime(seconds: number): string {
  if (seconds < 60) return `${String(Math.round(seconds))}s`
  if (seconds < 3600) return `${String(Math.floor(seconds / 60))}m`
  const hours = Math.floor(seconds / 3600)
  const minutes = Math.floor((seconds % 3600) / 60)
  return minutes > 0 ? `${String(hours)}h ${String(minutes)}m` : `${String(hours)}h`
}

/** 4s, 5m, 2h. Used for ages that can be large. */
export function formatAge(seconds: number | null | undefined): string {
  if (seconds == null) return ''
  if (seconds < 60) return `${String(Math.round(seconds))}s`
  if (seconds < 3600) return `${String(Math.round(seconds / 60))}m`
  return `${String(Math.round(seconds / 3600))}h`
}
