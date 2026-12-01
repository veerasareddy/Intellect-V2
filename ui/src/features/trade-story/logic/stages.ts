// How a stage groups a trade and what it is called on screen. The stage names are the
// ones the mock engine emits today; the Rust engine will emit the trade state machine (08), and
// this file is the one place that mapping changes.
const COMPLETED = new Set(['closed', 'sell_filled'])
const REJECTED = new Set(['strategy_fail', 'strategy_rejected', 'buy_rejected', 'failed', 'expired'])
const SIGNAL_ONLY = new Set(['scanner_signal', 'strategy_pass'])
export type TradeGroup = 'completed' | 'active' | 'rejected' | 'signal'
interface Staged { readonly current_stage: string; readonly entry_price?: number | null | undefined }
export function groupOf(trade: Staged): TradeGroup {
  const stage = trade.current_stage.toLowerCase()
  if (COMPLETED.has(stage)) return 'completed'
  if (REJECTED.has(stage) && trade.entry_price == null) return 'rejected'
  return SIGNAL_ONLY.has(stage) ? 'signal' : 'active'
}
type StageTone = 'good' | 'warn' | 'info' | 'bad' | 'muted'
interface StageMeta { readonly label: string; readonly tone: StageTone }
const META: Readonly<Record<string, StageMeta>> = {
  closed: { label: 'Closed', tone: 'good' }, sell_filled: { label: 'Filled', tone: 'good' },
  monitoring: { label: 'Monitor', tone: 'warn' }, buy_filled: { label: 'Active', tone: 'warn' },
  buy_ready: { label: 'Ready', tone: 'info' }, buy_submitted: { label: 'Buying', tone: 'info' },
  sell_submitted: { label: 'Exiting', tone: 'warn' }, sell_rejected: { label: 'Sell Rej', tone: 'bad' },
  stop_stage_1: { label: 'Stop 1', tone: 'bad' }, stop_stage_2: { label: 'Stop 2', tone: 'bad' },
  strategy_fail: { label: 'Rejected', tone: 'muted' }, strategy_rejected: { label: 'Rejected', tone: 'muted' },
  buy_rejected: { label: 'Rejected', tone: 'bad' },
}
const words = (stage: string): string => stage.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase())
export const stageMeta = (stage: string): StageMeta => META[stage.toLowerCase()] ?? { label: words(stage), tone: 'muted' }
