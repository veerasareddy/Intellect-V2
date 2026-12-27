// How a trade was bought and how it ended, as cards of the story. Every figure is the engine's own:
// of the trade, of its latest receipt or of its journal; a span is the time between two records.
import type { JournalEvent, Receipt, Trade } from '@/contract/types'
import { percentWritten } from '@/shared/decimal'
import { formatHold } from '@/shared/duration'
import { etClockMs } from '@/shared/etTime'
import { exitView } from '@/shared/exits'
import { gapBetween } from '../logic/delta'
import { amountSign, amountText } from '../logic/tradeWords'
import { priceText } from '../logic/values'
import { expiredAs, expiryOf } from './ending'
import { factOf } from './steps'
import type { Card, Chip, Line, Tone } from './view'

export const FILLS = new Set(['ExecutionConfirmed', 'ExecutionCorrected'])

export const fillLine = (event: JournalEvent, currency: string | null): Line => ({
  label: `${event.event === 'ExecutionCorrected' ? 'Corrected fill' : 'Fill'} at ${etClockMs(event.at)}`,
  value: `${factOf(event, 'qty') ?? '—'} at ${factOf(event, 'px', currency) ?? '—'}`,
})

const after = (label: string, from: string, to: string): readonly Chip[] => {
  const gap = gapBetween(from, to)
  return gap === null ? [] : [{ label, value: gap.replace(/^\+/, '') }]
}

/** What the entry order got: the average price of its fills and how long they took. */
export function filledChips(order: JournalEvent, fills: readonly JournalEvent[], trade: Trade, currency: string | null): readonly Chip[] {
  const [first, last] = [fills[0], fills.at(-1)]
  if (first === undefined || last === undefined) return []
  const average: readonly Chip[] = trade.entry_px === null ? [] : [{ label: 'Average fill', value: priceText(trade.entry_px, currency), tone: 'gold' }]
  return [...average, ...after('First fill after', order.at, first.at), ...(first === last ? [] : after('Last fill after', order.at, last.at))]
}

function figureChips(latest: Receipt | undefined): readonly Chip[] {
  if (latest === undefined) return []
  const { gross, fees, net, return_on_premium_pct: share } = latest.figures
  const tone = (sign: number | null) => (sign === null || sign === 0 ? undefined : sign > 0 ? 'good' : 'bad')
  return [
    { label: 'Gross', value: amountText(gross) }, { label: 'Fees', value: amountText(fees, false) },
    { label: 'Net P&L', value: amountText(net), tone: tone(amountSign(net)) }, { label: 'Return', value: percentWritten(share) },
  ]
}

/** What the last record of the position leaves open. */
const open = (events: readonly JournalEvent[]): readonly Chip[] => {
  const last = events.filter((e) => e.event === 'AllocationChanged').at(-1)
  const left = last === undefined ? null : factOf(last, 'open_qty')
  return left === null ? [] : [{ label: 'Open quantity', value: left }]
}

const toneOf = (sign: number | null): Tone => (sign === null || sign === 0 ? 'info' : sign > 0 ? 'ok' : 'bad')

/** The end of a trade: why it ended, what it was sold at and what it made. None while it is not over. */
export function closedCard(events: readonly JournalEvent[], trade: Trade, latest: Receipt | undefined, currency: string | null): readonly Card[] {
  const expired = expiredAs(events)
  if (trade.closed === null || (expired === null && trade.exit_reason === null)) return []
  const reason = expired ?? exitView(trade.exit_reason).label
  const sells = events.filter((e) => FILLS.has(e.event) && (factOf(e, 'side') === 'Sell' || expiryOf(e) !== null))
  const sold: readonly Chip[] = trade.exit_px === null ? [] : [{ label: 'Average exit', value: priceText(trade.exit_px, currency), tone: 'gold' }]
  return [{
    key: 'closed', icon: '🏁', title: expired ?? (trade.exit_reason === 'FILL_PROTECTION' ? 'Target hit' : reason), ts: trade.closed,
    tone: toneOf(amountSign(trade.net)),
    chips: [{ label: 'Reason', value: reason }, ...sold, ...open(events), ...figureChips(latest), { label: 'Held', value: formatHold(trade.hold_s) }],
    checks: [], math: sells.map((e) => fillLine(e, currency)),
    callouts: trade.receipt?.status === 'VOID' ? ['This receipt is void: it is not counted in any figure.'] : [],
  }]
}
