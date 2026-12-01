import { useState } from 'react'
import type { PositionRow, Positions, WorkingOrder } from '@/data/positions'
export interface StripView {
  readonly positions: readonly PositionRow[]
  readonly orders: readonly WorkingOrder[]
  /** The row X would exit: the one clicked, else the one for the contract in the ticket, else the first. */
  readonly selected: PositionRow | null
  readonly select: (tradeId: string) => void
}
/** The positions and working orders of the instrument on screen, and which position is selected. */
export function useStripView(strip: Positions | null, symbol: string, contractId: string | null): StripView {
  const [picked, setPicked] = useState<string | null>(null)
  const positions = (strip?.positions ?? []).filter((p) => p.symbol === symbol)
  const orders = (strip?.orders ?? []).filter((o) => o.symbol === symbol)
  const selected = positions.find((p) => p.trade_id === picked) ?? positions.find((p) => p.contract_id === contractId) ?? positions[0] ?? null
  return { positions, orders, selected, select: setPicked }
}
