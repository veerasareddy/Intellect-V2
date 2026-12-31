// Where an order of this page goes (16 §4, §6, REQ-UI-050). The account is only ever one that the engine
// has just named in `venues.list`: none is written here, and nothing is read from its text.
import type { Mode, Venue, VenueAccount } from '@/contract/types'
import { venueName } from '@/shared/figures'

export interface Route {
  /** Null while there is none, or the owner has not chosen between several. */
  readonly account: string | null
  readonly choices: readonly (VenueAccount & { readonly label: string })[]
  readonly environment: Mode['environment'] | null
  readonly simulated: boolean
  /** A live account: every order is confirmed. */
  readonly real: boolean
  /** Why no entry can be made on this route; null where one can. */
  readonly problem: string | null
}

const UNKNOWN: Route = { account: null, choices: [], environment: null, simulated: false, real: false, problem: null }

const none = (simulated: boolean): string => (simulated
  ? 'There is no account of the simulator now: load a sample session.'
  : 'No broker account is linked, so there is nothing to order on.')

/** `mode` and `venues` are null while they are not known or not current. */
export function routeFor(mode: Mode | null, venues: readonly Venue[] | null, picked: string | null): Route {
  if (mode === null) return { ...UNKNOWN, problem: 'Intellect has not said where your orders go.' }
  const { environment } = mode
  const simulated = mode.manual_route[environment] === 'SIM'
  const real = !simulated && environment === 'live'
  const base = { ...UNKNOWN, environment, simulated, real }
  if (venues === null) return { ...base, problem: 'Which account your order would go to is not known.' }
  const choices = venues
    .filter((v) => (v.id === 'sim') === simulated)
    .flatMap((v) => v.accounts.map((a) => ({ ...a, label: `${venueName(v.id)} ${a.shown}` })))
  const chosen = choices.find((c) => c.account === picked) ?? (choices.length === 1 ? choices[0] : undefined)
  if (chosen === undefined) return { ...base, choices, problem: choices.length === 0 ? none(simulated) : 'Choose the account your order goes to.' }
  return { ...base, account: chosen.account, choices }
}

/** The route in words, next to BUY. */
export function routeWords(route: Route): string {
  const chosen = route.choices.find((c) => c.account === route.account)
  return chosen === undefined ? '—' : `${chosen.label}${route.real ? ' · LIVE' : ''}`
}
