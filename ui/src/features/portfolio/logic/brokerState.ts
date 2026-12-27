import type { Venue, VenueState } from '@/contract/types'

/** What a venue's state means for the owner, in one word. */
export function stateWord(venue: Venue['id'], state: VenueState | null): string {
  if (venue === 'sim') return 'simulated'
  if (state === null) return 'state unknown'
  if (state === 'READY') return 'connected'
  if (state === 'DOWN' || state === 'DISCONNECTED') return 'offline'
  return state.toLowerCase().replace(/_/g, ' ')
}

/** Figures are shown while the account is connected, and always for the simulator, which is inside Intellect. A broker's old balance is not passed off as current. */
export const showsFigures = (venue: Venue['id'], state: VenueState | null): boolean => venue === 'sim' || state === 'READY'

/** Few left reads as a warning; none left reads as a stop. */
export function dayTradesTone(left: number | null): 'good' | 'warn' | 'bad' | 'none' {
  if (left === null) return 'none'
  return left <= 0 ? 'bad' : left === 1 ? 'warn' : 'good'
}

/** Whether any broker is connected, said for the chip of the page. */
export function connection(venues: readonly Venue[]): 'connected' | 'offline' {
  return venues.some((v) => v.state === 'READY') ? 'connected' : 'offline'
}
