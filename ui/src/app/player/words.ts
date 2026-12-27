// How the player's figures read. It only writes what the engine sent in plainer form.
import type { Fact, JournalEvent, LoadedSession, PlayedSession, PlayedWith, StopList } from '@/contract/types'

const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December']

/** `20270310` as `March 10, 2027`, and anything else as it came. */
function dayText(date: string): string {
  const [, year, month, day] = /^(\d{4})(\d{2})(\d{2})$/.exec(date) ?? []
  const name = MONTHS[Number(month) - 1]
  return name === undefined ? date : `${name} ${String(Number(day))}, ${String(year)}`
}

/** A row that is not simulated would be real, whatever was loaded. */
export const simulatedOnly = (list: StopList): boolean => [...list.positions, ...list.orders].every((one) => one.simulated)

/** The session as the owner reads it. The locked page is not told the date. */
export function sessionName(session: string, date?: string): string {
  const name = session === 'sample-day' ? 'Sample day' : session
  return date === undefined ? name : `${name}, ${dayText(date)}`
}

/** The label of the data stays as the engine gives it; the word after it says what it means. */
export const kindText = (kind: PlayedSession['kind']): string => (kind === 'SYNTHETIC' ? 'SYNTHETIC (invented)' : kind)

export const runsText = (runs: PlayedWith): string => (runs === 'OWN' ? 'A copy of your own' : 'The ones that come with Intellect')

/** The engine's `25000.00` as `$25,000.00`. It is grouped as text and never read as a number. */
export function capitalText(amount: string): string {
  const [, whole, cents = ''] = /^(\d+)(?:\.(\d+))?$/.exec(amount) ?? []
  return whole === undefined ? `USD ${amount}` : `$${whole.replace(/\B(?=(\d{3})+$)/g, ',')}.${cents.padEnd(2, '0')}`
}

/** True for digits with at most two after a point, above zero. "25.000" may mean 25,000, so it is not taken. */
export const amountClear = (text: string): boolean => /^\d+(\.\d{1,2})?$/.test(text) && /[1-9]/.test(text)

/** A pause and a fault that stopped the day look the same, so only what is seen is said. */
export function stateText(loaded: LoadedSession): string {
  if (loaded.over) return 'The day is over'
  return loaded.playing ? 'Playing' : 'Standing still'
}

/** `FeedQualityChanged` as `Feed quality changed`. */
export function eventTitle(name: string): string {
  const words = name.replace(/([a-z0-9])([A-Z])/g, '$1 $2').toLowerCase()
  return words.charAt(0).toUpperCase() + words.slice(1)
}

function factValue({ value }: Fact): string {
  if (value.kind === 'MONEY') return `${value.value.currency} ${value.value.amount}`
  if (value.kind === 'REASON') return value.value.message
  if (value.kind === 'PERCENT') return `${value.value}%`
  return String(value.value)
}

/** The fields of a record in one line; a refused order says why. */
export function eventDetail(event: JournalEvent): string {
  const facts = event.facts.map((fact) => `${fact.name.replaceAll('_', ' ')} ${factValue(fact)}`)
  const refused = event.reject === null ? [] : [event.reject.message]
  return [...facts, ...refused].join(' · ')
}

/**
 * The records of one step: those after the moment it was pressed at, up to the moment the day has
 * reached. The rest came before it. `from` is null where no step was taken.
 */
export function splitByStep(events: readonly JournalEvent[], from: string | null, to: string) {
  if (from === null) return { step: null, earlier: events }
  const start = Date.parse(from)
  const end = Date.parse(to)
  const step = events.filter((event) => Date.parse(event.at) > start && Date.parse(event.at) <= end)
  return { step, earlier: events.filter((event) => Date.parse(event.at) <= start) }
}
