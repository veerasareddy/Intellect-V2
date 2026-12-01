// The cards of the trade itself: plan, entry, protection, exit and settlement, read from the journal.
import type { DecisionView, ReceiptView, TimelineEvent } from '@engine/contract/live'
import type { Trade } from '@engine/authority'
import { emptyCard, millis, money, num, pct, text, type Card } from './types'
import { cardTone, currencyOf, diff, fills, last, n, s, shortContract, signTone, vwap, quantity, words, type Payload } from './util'
const EXIT_TITLE: Readonly<Record<string, string>> = { TARGET: 'Target hit', OWNER_FLATTEN: 'Closed by owner', OWNER_LIMIT_EXIT: 'Owner limit exit', PROFIT_LOCKED: 'Profit locked', DRY_RUN_AUTO_CLOSE: 'Dry run close', KILL_SWITCH: 'Kill switch' }
export const exitTitle = (reason: string | null): string => (reason === null ? 'Exit' : (EXIT_TITLE[reason] ?? (reason.includes('STOP') ? 'Stop hit' : words(reason))))
const ofType = (events: readonly TimelineEvent[], type: string): TimelineEvent[] => events.filter((e) => e.type === type)
const entryOrder = (events: readonly TimelineEvent[]): TimelineEvent | undefined => events.find((e) => e.type === 'OrderCreated' && e.data.role === 'ENTRY')
const price = (v: unknown): number | null => { const x = n(v); return x === null ? null : x / 1e6 }

export function planCard(t: Trade, hasDecision: boolean): Card {
  const c = emptyCard('plan', '📝', 'Trade planned', t.createdTs)
  c.chips = [text('Contract', shortContract(t.contract), 'cyan'), num('Quantity', t.qtyOrdered, 0), text('Origin', t.origin), text('Management', t.policy), text('Shield', t.shield ?? 'none'), pct('Target', t.targetPct * 100, 0), text('Config version', `v${String(t.configVersion)}`)]
  if (!hasDecision) c.chips.push(text('Decision', t.origin === 'MANUAL' ? 'none: entered by hand' : 'not stored'))
  return c
}
export function entryCard(t: Trade, events: readonly TimelineEvent[], d: DecisionView | null): Card | null {
  const created = entryOrder(events)
  if (!created) return null
  const buys = fills(events, 'BUY')
  const cur = currencyOf(t.contract)
  const limit = price(created.data.limit)
  const avg = vwap(buys)
  const done = last(buys)
  const c = emptyCard('entry', '⚡', buys.length ? 'Entry order filled' : 'Entry order working', done?.ts ?? created.ts, buys.length ? 'ok' : 'warn')
  const better = limit === null ? null : diff(limit, avg)
  c.chips = [text('Order', s(created.data.order)), money('Limit', limit, cur), num('Ordered', n(created.data.qty), 0), num('Filled', quantity(buys), 0, 'good'), money('Average fill', avg, cur, { tone: 'gold' }), money('Better than limit by', better, cur, { tone: signTone(better) }), money('Versus mid at decision', diff(avg, d?.snapshot?.option?.mid), cur, { sign: true }), millis('First fill after order', buys[0] ? buys[0].ts - created.ts : null), millis('Complete after order', done ? done.ts - created.ts : null)]
  c.math = buys.map((f, i) => ({ label: `Fill ${String(i + 1)}`, value: { kind: 'money' as const, amount: f.px, currency: cur }, note: `${String(f.qty)} contracts` }))
  return c
}
export function protectionCard(t: Trade, events: readonly TimelineEvent[]): Card | null {
  const orders = events.filter((e) => e.type === 'OrderCreated' && e.data.role === 'PROTECT')
  const shields = ofType(events, 'ShieldStateChanged')
  if (orders.length === 0 && shields.length === 0) return null
  const c = emptyCard('protection', '🛡', 'Protection', orders[0]?.ts ?? shields[0]?.ts ?? null)
  const firstFill = fills(events, 'BUY')[0]
  const replaced = events.filter((e) => e.type === 'OrderStateChanged' && e.data.reason === 'CANCEL_REPLACE' && e.data.state === 'CANCELLED').length
  c.chips = [text('Shield', t.shield ?? 'none'), pct('Target', t.targetPct * 100, 0), num('Protective orders', orders.length, 0), money('Target price', price(last(orders)?.data.limit), currencyOf(t.contract), { tone: 'gold' }), millis('Protected after first fill', firstFill && orders[0] ? orders[0].ts - firstFill.ts : null)]
  if (replaced > 0) c.callouts.push({ tone: 'info', text: `The protective order was cancelled and replaced ${String(replaced)} time(s) as the position grew with each partial fill.` })
  return c
}
export function exitCard(t: Trade, events: readonly TimelineEvent[], receipt: ReceiptView | null): Card | null {
  const sells = fills(events, 'SELL')
  if (sells.length === 0) return null
  const cur = currencyOf(t.contract)
  const net = receipt ? Number(receipt.net) : null
  const c = emptyCard('exit', '🏁', exitTitle(t.exitReason), last(sells)?.ts ?? null, cardTone(net))
  c.chips = [text('Reason', t.exitReason), money('Average exit', vwap(sells), cur, { tone: 'gold' }), num('Contracts sold', quantity(sells), 0), text('Broker position', events.some((e) => e.type === 'BrokerPositionQueried') ? 'flat (0)' : null, 'good')]
  if (receipt) c.chips.push(money('Gross', Number(receipt.gross), cur, { sign: true }), money('Fees', Number(receipt.fees), cur), money('Net P&L', net, cur, { sign: true, tone: signTone(net) }), pct('Return', receipt.returnPct, 1, { sign: true }), millis('Held', receipt.holdS * 1000))
  return c
}
const sumOf = (lines: unknown, side: 'dr' | 'cr'): number => (Array.isArray(lines) ? lines.reduce((a: number, l: unknown) => a + (n((l as Payload)[side]) ?? 0), 0) : 0)
const isBalanced = (e: TimelineEvent): boolean => sumOf(e.data.lines, 'dr') === sumOf(e.data.lines, 'cr')
export function settlementCard(t: Trade, events: readonly TimelineEvent[]): Card | null {
  const receipt = last(ofType(events, 'ReceiptIssued'))
  if (!receipt) return null
  const ledger = ofType(events, 'LedgerEntryPosted')
  const balanced = ledger.every(isBalanced)
  const status = s(receipt.data.status)
  const wealth = events.find((e) => e.type === 'WealthPosted')
  const c = emptyCard('settlement', '🧾', 'Receipt and wealth', receipt.ts, balanced ? 'ok' : 'bad')
  c.chips = [text('Receipt', s(receipt.data.receipt)), text('Status', status, status === 'FINAL' ? 'good' : 'warn'), num('Revision', n(receipt.data.revision), 0), num('Ledger entries', ledger.length, 0), text('Ledger balanced', balanced ? 'yes' : 'NO', balanced ? 'good' : 'bad'), money('Wealth posting', wealth ? price(wealth.data.amount) : null, currencyOf(t.contract), { sign: true, tone: 'gold' }), text('Plan', wealth ? s(wealth.data.plan) : null)]
  return c
}
