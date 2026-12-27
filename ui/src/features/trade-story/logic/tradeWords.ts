// How a trade of the engine reads: the words of its state and receipt, and how an amount and a share
// are written. Nothing is added up or compared with anything.
import type { Amount, Trade } from '@/contract/types'
import { formatMoney } from '@/shared/money'

type TradeGroup = 'completed' | 'active' | 'rejected'
type Tone = 'good' | 'warn' | 'info' | 'bad' | 'muted'

const STATES: Readonly<Record<Trade['state'], { readonly label: string; readonly tone: Tone; readonly group: TradeGroup }>> = {
  PLANNED: { label: 'Ready', tone: 'info', group: 'active' },
  ENTRY_WORKING: { label: 'Buying', tone: 'info', group: 'active' },
  OPEN: { label: 'Active', tone: 'warn', group: 'active' },
  EXITING: { label: 'Exiting', tone: 'warn', group: 'active' },
  FLAT_ENTRY_WORKING: { label: 'Flat, entry working', tone: 'warn', group: 'active' },
  FLAT_PENDING_FINAL: { label: 'Closing', tone: 'warn', group: 'active' },
  EXPIRY_PENDING_SETTLEMENT: { label: 'Awaiting settlement', tone: 'warn', group: 'active' },
  CLOSED_FINAL: { label: 'Closed', tone: 'good', group: 'completed' },
  ABANDONED: { label: 'Not traded', tone: 'muted', group: 'rejected' },
}
export const stateOf = (trade: Pick<Trade, 'state'>) => STATES[trade.state]

export const amountText = (amount: Amount | null, sign = true): string =>
  (amount === null ? '—' : formatMoney(Number(amount.amount), amount.currency, { sign }))
export const amountSign = (amount: Amount | null): number | null => (amount === null ? null : Math.sign(Number(amount.amount)))
