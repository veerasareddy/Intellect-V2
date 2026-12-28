import type { Trade } from '@/contract/types'
import { plainWord } from '@/shared/decimal'

/** The option in words; a trade from outside has only its own. */
export function contractText({ contract, other_contract: other }: Trade): string {
  if (contract === null) return other ?? '—'
  return `${contract.instrument} ${String(Number(contract.strike))} ${contract.side === 'CALL' ? 'Call' : 'Put'}`
}

/** Where the order went. */
export const brokerText = ({ route }: Trade): string => (route.manual_route === 'SIM' ? 'Simulator' : route.destination)

/** The state of the receipt, in words; a trade without one has none to say. */
export const receiptText = ({ receipt }: Trade): string => (receipt === null ? '—' : plainWord(receipt.status).replace(/^\w/, (c) => c.toUpperCase()))

export const BOOK = { LIVE: 'Live', PAPER: 'Paper', DRY: 'Dry run' } as const
