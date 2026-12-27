import { useMemo, useState } from 'react'
import type { ConfigReceipt, DecisionDetail,JournalEvent, Receipt, Trade } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import { decisionLogEngine, type DecisionLogEngine } from '@/data/decisionLog'
import { tradeRecordEngine, type TradeRecordEngine } from '@/data/tradeRecord'
import { tradesEngine, type TradesEngine } from '@/data/trades'
import type { Asked } from '@/shared/useAsked'
import { useAskedOnChange } from '@/shared/useAskedOnChange'
import { usePageActive } from '@/shared/usePageActive'
import { currencyIn } from '../logic/values'
import { useNews } from '../news'

export interface StoryRecord {
  readonly trade: Trade
  readonly events: readonly JournalEvent[]
  readonly configReceipt: ConfigReceipt | null
  /** Null when the engine did not decide the entry. */
  readonly decision: DecisionDetail | null
  /** Empty while the trade has no receipt. */
  readonly receipts: readonly Receipt[]
}

export function useStoryEngines() {
  const [engines] = useState(() => {
    const trades = tradesEngine()
    const record = tradeRecordEngine()
    const log = decisionLogEngine()
    return trades === null || record === null || log === null ? null : { trades, record, log }
  })
  return engines
}
export type StoryEngines = NonNullable<ReturnType<typeof useStoryEngines>>

interface Engines { readonly trades: TradesEngine; readonly record: TradeRecordEngine; readonly log: DecisionLogEngine }

const UNFIT = { kind: 'unfit' } as const

/** The trade and everything recorded of it. A part that cannot be read makes the whole story unread: half a story could pass for all of it. */
async function read({ trades, record, log }: Engines, tradeId: string): Promise<Answer<StoryRecord> | typeof UNFIT> {
  const trade = await trades.get(tradeId)
  if (trade.kind !== 'answer') return trade
  if (trade.data.trade_id !== tradeId) return UNFIT
  const [line, decision, receipts] = await Promise.all([record.timeline(tradeId), decided(log, trade.data), receipted(record, trade.data)])
  if (line.kind !== 'answer') return line
  if (decision.kind !== 'answer') return decision
  if (receipts.kind !== 'answer') return receipts
  return { kind: 'answer', data: { trade: trade.data, events: line.data.events, configReceipt: line.data.config_receipt, decision: decision.data, receipts: receipts.data } }
}

/** The decision of a trade that the engine decided; nothing is asked for another. */
async function decided(log: DecisionLogEngine, { decision_id: id }: Trade): Promise<Answer<DecisionDetail | null>> {
  return id === null ? { kind: 'answer', data: null } : log.decision(id)
}

async function receipted(record: TradeRecordEngine, { receipt }: Trade): Promise<Answer<readonly Receipt[]>> {
  if (receipt === null) return { kind: 'answer', data: [] }
  const history = await record.receipts(receipt.receipt_id)
  return history.kind === 'answer' ? { kind: 'answer', data: history.data.revisions } : history
}

/** The currency of the trade's prices: of the first amount recorded of it. Null: prices are shown bare. */
export function currencyOf({ trade, receipts, events }: StoryRecord): string | null {
  const money = events.flatMap((e) => e.facts).flatMap((f) => (f.value.kind === 'MONEY' ? [f.value.value] : []))
  return currencyIn([trade.net, ...receipts.map((r) => r.figures.net), ...money])
}

export function useStory(engines: StoryEngines, tradeId: string): Asked<StoryRecord> {
  const ask = useMemo(() => () => read(engines, tradeId), [engines, tradeId])
  return useAskedOnChange(ask, useNews().trades, usePageActive())
}
