// How the figures of the engine read on a page. Writing only: nothing is added or averaged, and a
// value that is absent is "—", never zero. Both pages with statistics use these, so that the same
// trades read the same.
import type { Amount, StatsSummary, Trade, Venue } from '@/contract/types'
import { percentWritten, written } from './decimal'
import { formatMoney } from './money'

export const amountText = (amount: Amount | null, sign = true): string =>
  (amount === null ? '—' : formatMoney(Number(amount.amount), amount.currency, { sign }))
export const amountSign = (amount: Amount | null): number | null => (amount === null ? null : Math.sign(Number(amount.amount)))

/** The number of a price, or null where the engine wrote a word or nothing, so none becomes NaN. */
export const priceNumber = (text: string | null): number | null => (text === null || !/^-?\d+(\.\d+)?$/.test(text) ? null : Number(text))

/** A price with its currency, and every decimal that says something; bare while none is known. */
export function priceWritten(text: string | null, currency: string | null): string {
  const value = priceNumber(text)
  if (value === null) return '—'
  const places = Math.max(2, (text?.split('.')[1] ?? '').replace(/0+$/, '').length)
  return currency === null ? written(text, places) : formatMoney(value, currency, { decimals: places })
}

type Sign = 'good' | 'bad' | 'muted'
/** A fall, which the engine sends as a size: written with a minus, and nothing where nothing fell. */
export const fallText = (amount: Parameters<typeof amountSign>[0]): string => `${amountSign(amount) === 1 ? '-' : ''}${amountText(amount, false)}`

export const toneOfSign = (sign: number | null): Sign => (sign === null || sign === 0 ? 'muted' : sign > 0 ? 'good' : 'bad')

/** A share of one, the way every page writes a win rate. */
export const winText = (share: string | null): string => percentWritten(share)

/** Profit factor is wins over losses. With no losing trade it has no value, and the page says why. */
export function profitText(of: Pick<StatsSummary, 'profit_factor' | 'avg_win' | 'avg_loss'> | null): string {
  if (of === null) return '—'
  if (of.profit_factor !== null) return written(of.profit_factor)
  return of.avg_win !== null && of.avg_loss === null ? 'no losses' : '—'
}

const VENUES: Readonly<Record<Venue['id'], string>> = { ibkr: 'IBKR', tastytrade: 'Tastytrade', sim: 'Simulator' }
/** Whether a broker is connected. The simulator is inside Intellect and never makes "Broker Connected" (ADR-0060 point 2). */
export const brokerConnected = (venues: readonly Venue[]): boolean => venues.some((v) => v.id !== 'sim' && v.state === 'READY')
/**
 * Whether no broker is linked: the engine gives a broker that is not linked no state, and the simulator
 * is no broker (28 F1a, ADR-0060). It is a fact, never a fault.
 */
export const noBrokerLinked = (venues: readonly Venue[]): boolean => venues.every((v) => v.id === 'sim' || v.state === null)
export const venueName = (venue: Venue['id']): string => VENUES[venue]
/** The option in words; a trade from outside has only its own. */
export function contractText({ contract, other_contract: other }: Trade): string {
  if (contract === null) return other ?? '—'
  return `${contract.instrument} ${String(Number(contract.strike))} ${contract.side === 'CALL' ? 'Call' : 'Put'}`
}
