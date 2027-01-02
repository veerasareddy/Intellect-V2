// The checks of a ticket in words (28 §3). The verdict and its reason are the engine's.
import type { CheckName, PreflightCheck } from '@/contract/types'

export const CHECK_NAMES: Readonly<Record<CheckName, string>> = {
  venue_ready: 'Broker ready', kill_switch: 'Kill switch', safety_state: 'Safety state', session_open: 'Market session',
  feed_fresh: 'Fresh price', tick_grid: 'Price step', fat_finger: 'Price near the market', max_qty: 'Largest quantity',
  max_positions: 'Open positions', order_rate: 'Orders per minute', position_cost: 'Cost of the position',
  buying_power: 'Buying power', committed_risk: 'Money at risk', daily_loss: 'Loss of the day',
}

export const firstFailed = (checks: readonly PreflightCheck[]): string => {
  const failed = checks.find((c) => c.result === 'FAIL')
  return failed === undefined ? 'a check failed' : CHECK_NAMES[failed.name]
}
