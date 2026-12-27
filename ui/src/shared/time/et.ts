// Dates and clock times in the US market zone, named explicitly (05 §3a). The browser's own zone is
// never used for a trading day: "today" is the New York session date wherever the owner sits.
const ZONE = 'America/New_York'
const DAY_MS = 86_400_000
const dateFormat = new Intl.DateTimeFormat('en-CA', { timeZone: ZONE, year: 'numeric', month: '2-digit', day: '2-digit' })
/** YYYY-MM-DD of the instant in New York. */
export const etDate = (ms: number): string => dateFormat.format(ms)
/** The New York date `days` days before the instant's New York date. */
export const etDateBefore = (ms: number, days: number): string => etDate(ms - days * DAY_MS)
const clockFormat = new Intl.DateTimeFormat('en-US', { timeZone: ZONE, hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false })
/** HH:MM:SS ET of an ISO timestamp; "—" when it is missing or not a date. The zone is part of the text. */
export function etClock(iso: string | null | undefined): string {
  if (!iso) return '—'
  const ms = Date.parse(iso)
  return Number.isNaN(ms) ? '—' : `${clockFormat.format(ms).replace(/^24:/, '00:')} ET`
}
const dateTimeFormat = new Intl.DateTimeFormat('en-US', { timeZone: ZONE, month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false })
/** "Nov 29, 14:50 ET" for an ISO timestamp; "—" when missing or invalid. A table whose header names the zone can drop it per cell. */
export function etDateTime(iso: string | null | undefined, options: { zone?: boolean } = {}): string {
  if (!iso) return '—'
  const ms = Date.parse(iso)
  if (Number.isNaN(ms)) return '—'
  const text = dateTimeFormat.format(ms).replace(/ 24:/, ' 00:')
  return options.zone === false ? text : `${text} ET`
}
const clockMsFormat = new Intl.DateTimeFormat('en-US', { timeZone: ZONE, hour: '2-digit', minute: '2-digit', second: '2-digit', fractionalSecondDigits: 3, hour12: false })
/** HH:MM:SS.mmm ET of an ISO timestamp, for steps that happen within a second of each other. */
export function etClockMs(iso: string | null | undefined): string {
  if (!iso) return '—'
  const ms = Date.parse(iso)
  return Number.isNaN(ms) ? '—' : `${clockMsFormat.format(ms).replace(/^24:/, '00:')} ET`
}
const twelveFormat = new Intl.DateTimeFormat('en-US', { timeZone: ZONE, hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: true })

/** "09:30:05 AM ET", as the sign-in page writes it. */
export const etClock12 = (ms: number): string => `${twelveFormat.format(ms).replace(/\s+/g, ' ')} ET`
