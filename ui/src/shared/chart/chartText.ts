import { formatMoney } from '../money'
/** The clock time of an instant in a named zone (an IANA name), 24-hour. A time means nothing without its zone. */
export function clockIn(iso: string, zone: string): string {
  return new Intl.DateTimeFormat('en-GB', { timeZone: zone, hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(new Date(iso))
}
/** The clock time of an instant in a named zone down to the second, so a fill is read at the moment it happened. */
export function clockSeconds(iso: string, zone: string): string {
  return new Intl.DateTimeFormat('en-GB', { timeZone: zone, hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23' }).format(new Date(iso))
}
/** The short name of a zone at an instant, such as EST or CST. */
export function zoneAbbreviation(zone: string, iso: string): string {
  return new Intl.DateTimeFormat('en-US', { timeZone: zone, timeZoneName: 'short' }).formatToParts(new Date(iso)).find((p) => p.type === 'timeZoneName')?.value ?? zone
}
export const price = (value: number | null, currency: string): string => (value === null ? '—' : formatMoney(value, currency))
/** A time-axis label: the clock, and the day first when it is not the day of the tick before, so a chart that joins two sessions never reads 15:22 then 09:40 with nothing between. */
export function tickLabel(iso: string, zone: string, before: string | null): string {
  const day = (t: string): string => new Intl.DateTimeFormat('en-CA', { timeZone: zone }).format(new Date(t))
  if (before === null || day(before) === day(iso)) return clockIn(iso, zone)
  return `${new Intl.DateTimeFormat('en-US', { timeZone: zone, month: 'short', day: 'numeric' }).format(new Date(iso))} ${clockIn(iso, zone)}`
}
