import { etClock, etDate } from '@/shared/etTime'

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

/** HH:MM:SS ET. */
export const formatClock = (value: string | null | undefined): string => etClock(value)

/** YYYY-MM-DD of the New York day. */
export function formatDate(value: string | null | undefined): string {
  const date = toDate(value)
  return date ? etDate(date.getTime()) : ''
}

/** HH:MM ET. */
export function formatMinute(value: string | null | undefined): string {
  const clock = etClock(value)
  return clock === '—' ? '' : `${clock.slice(0, 5)} ET`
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
