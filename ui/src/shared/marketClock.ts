// US equity market hours in New York time. Pure: give it a Date, get the label back.
// Regular session 09:30–16:00, pre-market 04:00–09:30, after-hours 16:00–20:00, weekends closed.
// Exchange holidays are not modelled here; the engine's exchange calendar owns that (spec 11).
type MarketTone = 'open' | 'extended' | 'closed'

interface MarketClock {
  readonly time: string
  readonly status: 'MARKET OPEN' | 'PRE-MARKET' | 'AFTER-HOURS' | 'MARKET CLOSED' | 'WEEKEND'
  readonly tone: MarketTone
}

const PARTS = new Intl.DateTimeFormat('en-US', {
  timeZone: 'America/New_York',
  weekday: 'short',
  hour: '2-digit',
  minute: '2-digit',
  second: '2-digit',
  hour12: false,
})

const OPEN_MIN = 9 * 60 + 30
const CLOSE_MIN = 16 * 60
const PRE_MIN = 4 * 60
const AFTER_END_MIN = 20 * 60

const part = (parts: Intl.DateTimeFormatPart[], type: Intl.DateTimeFormatPartTypes): string =>
  parts.find((p) => p.type === type)?.value ?? ''

function classify(weekday: string, minutes: number): Pick<MarketClock, 'status' | 'tone'> {
  if (weekday === 'Sat' || weekday === 'Sun') return { status: 'WEEKEND', tone: 'closed' }
  if (minutes >= OPEN_MIN && minutes < CLOSE_MIN) return { status: 'MARKET OPEN', tone: 'open' }
  if (minutes >= PRE_MIN && minutes < OPEN_MIN) return { status: 'PRE-MARKET', tone: 'extended' }
  if (minutes >= CLOSE_MIN && minutes < AFTER_END_MIN) return { status: 'AFTER-HOURS', tone: 'extended' }
  return { status: 'MARKET CLOSED', tone: 'closed' }
}

export function marketClock(now: Date): MarketClock {
  const parts = PARTS.formatToParts(now)
  const hour24 = Number(part(parts, 'hour')) % 24
  const minute = Number(part(parts, 'minute'))
  const hour12 = hour24 % 12 === 0 ? 12 : hour24 % 12
  const pad = (n: number) => String(n).padStart(2, '0')
  const time = `${pad(hour12)}:${pad(minute)}:${part(parts, 'second')} ${hour24 >= 12 ? 'PM' : 'AM'} ET`
  return { time, ...classify(part(parts, 'weekday'), hour24 * 60 + minute) }
}
