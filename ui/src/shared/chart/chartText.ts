import { formatMoney } from '../money'

// Every time on a chart is New York time, whatever the market's own zone is (REQ-UI-047).
const ZONE = 'America/New_York'
const minutes = new Intl.DateTimeFormat('en-GB', { timeZone: ZONE, hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })
const seconds = new Intl.DateTimeFormat('en-GB', { timeZone: ZONE, hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23' })
const day = new Intl.DateTimeFormat('en-CA', { timeZone: ZONE })
const dayName = new Intl.DateTimeFormat('en-US', { timeZone: ZONE, month: 'short', day: 'numeric' })
/** The ET clock time of an instant, 24-hour. The text beside it names the zone. */
export const clockIn = (iso: string): string => minutes.format(new Date(iso))
/** The ET clock time down to the second, so a fill is read at the moment it happened. */
export const clockSeconds = (iso: string): string => seconds.format(new Date(iso))
export const price = (value: number | null, currency: string): string => (value === null ? '—' : formatMoney(value, currency))
/** A time-axis label: the clock, and the day first when it is not the day of the tick before, so a chart that joins two sessions never reads 15:22 then 09:40 with nothing between. */
export function tickLabel(iso: string, before: string | null): string {
  if (before === null || day.format(new Date(before)) === day.format(new Date(iso))) return clockIn(iso)
  return `${dayName.format(new Date(iso))} ${clockIn(iso)}`
}
