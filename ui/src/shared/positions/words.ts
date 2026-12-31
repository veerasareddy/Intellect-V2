// What the engine says about a position, in words. Writing only: nothing here is worked out, and a
// value that is absent is "—", never zero.
import type { Amount, ContractQuote, Order, OrderRoute, Position } from '@/contract/types'
import { formatMoney } from '@/shared/money'
import { percentWritten, written } from '@/shared/decimal'
import { etClock } from '@/shared/etTime'

type Named = Pick<Position, 'contract' | 'other_contract'>

/** "SPX 5970 Call"; shares or an unnamed contract in the broker's own words. */
export function contractName({ contract: c, other_contract }: Named): string {
  if (c !== null) return `${c.instrument} ${String(Number(c.strike))} ${c.side === 'CALL' ? 'Call' : 'Put'}`
  return other_contract ?? '—'
}

export const money = (a: Amount | null, options: { sign?: boolean; whole?: boolean } = {}): string =>
  (a === null ? '—' : formatMoney(Number(a.amount), a.currency, options))

/** The colour of an amount, from its sign as the engine wrote it. */
export function toneOf(a: Amount | null): 'good' | 'bad' | 'muted' {
  if (a === null || Number(a.amount) === 0) return 'muted'
  return a.amount.startsWith('-') ? 'bad' : 'good'
}

const WHOLE_CENTS = /^-?\d+(\.\d{1,2}0*)?$/
export const price = (text: string | null): string => (text === null ? '—' : `$${written(text, WHOLE_CENTS.test(text) ? 2 : 4)}`)
export const percent = (text: string | null): string => (text === null ? '—' : `${Number(text) > 0 ? '+' : ''}${percentWritten(text)}`)

export function quoteText(q: ContractQuote): string {
  return `bid ${price(q.bid)} / ask ${price(q.ask)}`
}

/** How old a quote is; unknown is "no age". Fresh under 2 s, ageing under 5 s. */
export function quoteAge(ms: number | null): { text: string; tone: 'good' | 'warn' | 'bad' } {
  if (ms === null) return { text: '—', tone: 'bad' }
  const sec = ms / 1000
  return { text: sec < 10 ? `${sec.toFixed(1)}s` : `${String(Math.round(sec))}s`, tone: sec < 2 ? 'good' : sec < 5 ? 'warn' : 'bad' }
}

export const routeText = (route: OrderRoute): string => (route.manual_route === 'SIM' ? 'Simulator' : route.destination)
export const realMoney = (route: OrderRoute, book: Position['book']): boolean => route.manual_route === 'ACCOUNT' && route.real_money && book !== 'DRY'
export const BOOK: Readonly<Record<Position['book'], string>> = { LIVE: 'LIVE', PAPER: 'PAPER', DRY: 'DRY RUN' }

type Mark = NonNullable<Position['exit']>['reason']
export const RULE: Readonly<Record<Mark, string>> = {
  FILL_PROTECTION: 'protect the fill', SHIELD_REPRICE: 'move the target', SOFT_STOP: 'soft stop', TIME_STOP_PROFIT_LOCK: 'time stop, lock the profit',
  EXTENSION_LOSS: 'extra time ran out at a loss', HARD_STOP: 'hard stop', MAX_HOLD: 'longest hold', STALE_SELL_RESCUE: 'rescue an old sell',
  LIQUIDATION_WINDOW: 'closing time', OWNER_MODIFY: 'your change', OWNER_FLATTEN: 'you asked to close', OWNER_LIMIT_EXIT: 'your limit order',
}

type Tone = 'good' | 'warn' | 'bad' | 'muted'
interface Badge { readonly text: string; readonly tone: Tone; readonly detail: string }

const none = (p: Position): Badge => {
  if (p.policy === 'USER_MANAGED') return { text: 'None', tone: 'muted', detail: 'You manage this position; Intellect will not place a sell.' }
  if (p.policy === 'UNRESOLVED') return { text: 'None', tone: 'bad', detail: 'Nobody manages this position. Choose who does.' }
  if (p.entry_working) return { text: 'None yet', tone: 'warn', detail: 'The entry is still filling; protection follows each fill.' }
  return { text: 'None', tone: 'bad', detail: 'No protective order is working for this position.' }
}

/** The line of 28 for a position that only the owner sells, on the day its contract expires. */
export function beforeClose(p: Position, today: string | null): string | null {
  const c = p.contract
  // With today unknown the line is shown: it is true of the position either way.
  if (p.policy !== 'USER_MANAGED' || c === null || (today !== null && c.expiry !== today)) return null
  const exercised = c.instrument === 'SPY' || c.instrument === 'QQQ' ? ' An option in the money can be exercised.' : ''
  return `Intellect does not sell this position before the close.${exercised}`
}

const venueSaid = (text: string | null): string => (text === null ? '' : ` The broker said: “${text}”.`)

function refused(p: Extract<Position['protection'], { state: 'SLOW_RETRY' | 'CANNOT_PLACE' }>): Badge {
  const detail = `${p.reject.message}.${venueSaid(p.reject.venue_text)}`
  // With no time for a next try, nothing says that a try will come (19 §4).
  if (p.state === 'SLOW_RETRY') {
    return p.next_try === null
      ? { text: 'Refused', tone: 'bad', detail: `${detail} Next try: —.` }
      : { text: 'Refused, trying again', tone: 'bad', detail: `${detail} Next try at ${etClock(p.next_try)}.` }
  }
  return { text: 'Cannot protect', tone: 'bad', detail }
}

const covers = (held: Position['protection']): string => `${held.working} of ${held.required} contracts have a working sell order.`

function gap(held: Extract<Position['protection'], { state: 'GAP' }>): Badge {
  const detail = `${covers(held)} ${held.waits_for?.message ?? ''}`.trim()
  if (held.working === '0') return { text: 'Not covered', tone: 'bad', detail }
  return { text: `Partial ${held.working}/${held.required}`, tone: 'warn', detail }
}

const PLAIN: Readonly<Record<'PLACING' | 'REPLACING' | 'OVERLAP_DETECTED' | 'EXIT_MODE', Badge>> = {
  PLACING: { text: 'Sent, not confirmed', tone: 'warn', detail: 'The broker has not acknowledged the protective order yet.' },
  REPLACING: { text: 'Changing', tone: 'warn', detail: 'The protective order is being replaced.' },
  OVERLAP_DETECTED: { text: 'Too many sells', tone: 'bad', detail: 'More can be sold than is held. Intellect is cancelling the extra.' },
  EXIT_MODE: { text: 'Exiting', tone: 'muted', detail: 'The position is being sold.' },
}

const obligated = (held: Extract<Position['protection'], { state: 'OBLIGATED' }>): Badge =>
  ({ text: 'Not placed yet', tone: 'warn', detail: held.waits_for?.message ?? 'The sell order goes out now.' })

function stateBadge(p: Position): Badge {
  const { protection: held } = p
  if (held.state === 'NONE') return none(p)
  if (held.state === 'SLOW_RETRY' || held.state === 'CANNOT_PLACE') return refused(held)
  switch (held.state) {
    case 'COVERED': return { text: 'Covered', tone: 'good', detail: covers(held) }
    case 'GAP': return gap(held)
    case 'OBLIGATED': return obligated(held)
    case 'PLACING': case 'REPLACING': case 'OVERLAP_DETECTED': case 'EXIT_MODE': return PLAIN[held.state]
  }
}

/** Why what is held for a position cannot be taken as confirmed; null where nothing says so. */
export function unconfirmed(p: Position): string | null {
  if (p.exit?.waits_for?.position_unconfirmed === true) return 'The broker has not confirmed what you hold.'
  return p.reconciling ? 'Intellect is still checking this position against the broker.' : null
}

/** How the protection reads (REQ-UI-026). What is old or unconfirmed is never shown as protected. */
export function protectionBadge(p: Position, old: boolean): Badge {
  const badge = stateBadge(p)
  const doubt = unconfirmed(p)
  if (old) return { text: `${badge.text} (old)`, tone: 'muted', detail: 'This is the last word received; it may have changed.' }
  if (doubt !== null && badge.tone === 'good') return { text: `${badge.text}, not confirmed`, tone: 'warn', detail: `${badge.detail} ${doubt}` }
  return badge
}

/** Where the protective order and the shield live, so the owner knows what survives a sleeping computer (A11). */
export function protectionPlace(p: Position): string | null {
  const places: string[] = []
  if (p.protection.working !== '0') places.push(p.book === 'DRY' || p.route.manual_route === 'SIM' ? 'simulated, nothing rests at a broker' : 'the sell order rests at the broker')
  if (p.shield !== null) places.push('the shield runs on this computer and stops if it sleeps')
  return places.length === 0 ? null : places.join('; ')
}

export const orderKind = (o: Order): string => ({ ENTRY: 'entry', PROTECT: 'target', EXIT: 'exit', UNKNOWN: 'purpose unknown' })[o.role]
/** Who placed an order, by the origin of its trade (19 §4, ADR-0060). */
export const placedBy = (o: Order): string => ({ STRATEGY: 'placed by Intellect', MANUAL: 'placed by you', EXTERNAL: 'placed outside Intellect' })[o.origin]
/** An order that the engine placed for itself to sell; cancelling it hands the position to the owner (13 §5c). */
export const isEnginesSell = (o: Order): boolean => (o.role === 'PROTECT' || o.role === 'EXIT') && o.reason !== 'OWNER_LIMIT_EXIT'
export const isOwnersLimit = (o: Order): boolean => (o.role === 'PROTECT' || o.role === 'EXIT') && o.reason === 'OWNER_LIMIT_EXIT'
