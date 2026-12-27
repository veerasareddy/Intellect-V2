// The words of the top bar (16 §6). They turn what the engine said into text and decide nothing.
// A value that the engine has not said is "unknown", never one of the known ones.
import { z } from 'zod'
import type { Mode, SafetyBlock } from '@/contract/types'

export interface Label {
  readonly text: string
  readonly tone: 'neutral' | 'live' | 'warn' | 'offline' | 'halted'
}

export const environmentPill = (mode: Mode | null): Label => {
  if (mode === null) return { text: 'ENVIRONMENT UNKNOWN', tone: 'warn' }
  return mode.environment === 'live' ? { text: 'LIVE', tone: 'live' } : { text: 'PAPER', tone: 'neutral' }
}

/** Whether automated entries are simulated, sent to paper or sent as real orders. */
export const autoChip = (mode: Mode): Label => {
  if (mode.dry_run[mode.environment]) return { text: '🛡 AUTO: DRY RUN', tone: 'warn' }
  return mode.environment === 'live' ? { text: '🔴 AUTO: REAL ORDERS', tone: 'live' } : { text: 'AUTO: PAPER ORDERS', tone: 'neutral' }
}

/** Where a manual order goes. The contract has no account number yet, so none is shown. */
export const routeBadge = (mode: Mode): Label => {
  if (mode.manual_route[mode.environment] === 'SIM') return { text: '🧪 SIM', tone: 'neutral' }
  return mode.environment === 'live' ? { text: '🔴 LIVE ACCOUNT — REAL MONEY', tone: 'live' } : { text: 'PAPER ACCOUNT', tone: 'warn' }
}

/** What is open, with positions and working orders kept apart; empty where nothing is. */
export const openWords = ({ positions, orders, unmatched }: { positions: number; orders: number; unmatched: number }): string => {
  const said = (count: number, one: string, more: string) => (count === 0 ? [] : [`${String(count)} ${count === 1 ? one : more}`])
  return [
    ...said(positions, 'position open', 'positions open'),
    ...said(orders, 'order working', 'orders working'),
    ...said(unmatched, 'sale not matched to a trade', 'sales not matched to a trade'),
  ].join(' · ')
}

/** Where a block holds, in words. */
export const scopeText = (block: SafetyBlock): string => {
  switch (block.scope) {
    case 'PLATFORM': return 'All trading'
    case 'VENUE': return `Broker ${block.key}`
    case 'ACCOUNT': return `Account ${block.key}`
    case 'INSTRUMENT': return block.key
    case 'EXPOSURE': return `Contract ${block.key}`
    case 'STRATEGY': return `Strategy ${block.key}`
    case 'PLAN': return `Automated entries of plan ${block.key.wealth_plan} (${block.key.environment})`
  }
}

/** What the engine says starts again, or what turns on, when it asks for a confirmation (19 §4). */
const asked = z.object({ action: z.string(), environment: z.string(), auto_orders: z.string(), active_strategies: z.number() })

export function confirmationText(evidence: unknown): string | null {
  const read = asked.safeParse(evidence)
  if (!read.success) return null
  const { action, environment, auto_orders, active_strategies } = read.data
  const strategies = `${String(active_strategies)} active ${active_strategies === 1 ? 'strategy' : 'strategies'}`
  return `${action}. Environment: ${environment}. ${auto_orders}. ${strategies} can start again.`
}
