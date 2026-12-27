// What happened to one trade (19 §4, `trades.timeline`) and every revision of its receipt
// (`receipts.get`), inside the app only.
import { z } from 'zod'
import type { ConfigReceipt, JournalEvent,Receipt, ReceiptFigures, ReceiptHistory, TradeTimeline } from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Answer, type Transport } from './bridge'
import { AMOUNT } from './statistics'

const text = z.string()
const word = text.nullable()
const count = z.number().int().nonnegative()
const reason = z.strictObject({ reason_code: text, message: text })
const fact = z.strictObject({
  name: text,
  value: z.discriminatedUnion('kind', [
    z.strictObject({ kind: z.literal('TEXT'), value: text }), z.strictObject({ kind: z.literal('COUNT'), value: count }),
    z.strictObject({ kind: z.literal('QTY'), value: text }), z.strictObject({ kind: z.literal('PRICE'), value: text }),
    z.strictObject({ kind: z.literal('PERCENT'), value: text }), z.strictObject({ kind: z.literal('MONEY'), value: AMOUNT }),
    z.strictObject({ kind: z.literal('REASON'), value: reason }),
  ]),
})
export const JOURNAL_EVENT = contractSchema<JournalEvent>()(z.strictObject({
  event_id: text, at: text, event: text, trade_id: word, order_id: word, facts: z.array(fact),
  reject: z.strictObject({ reason_code: text, message: text, venue_text: word }).nullable(),
}))
const setting = z.union([z.boolean(), z.number(), text, z.array(text), z.null()])
const configReceipt = contractSchema<ConfigReceipt>()(z.strictObject({
  config_version: count, config_hash: text, resolved: z.record(text, z.strictObject({ value: setting, source: text })), waiting: z.array(text),
  adjustments: z.array(z.strictObject({ field: text, configured: setting, applied: setting, reason: z.strictObject({ reason_code: text, message: text }) })),
}))
const timeline = contractSchema<TradeTimeline>()(z.strictObject({ events: z.array(JOURNAL_EVENT), config_receipt: configReceipt.nullable() }))

const figures = contractSchema<ReceiptFigures>()(z.strictObject({
  lots: z.array(z.strictObject({ opened_by: text, closed_by: z.array(text), qty: text, cost: text, exit_vwap: text, realized: AMOUNT, hold_s: count })),
  entry_vwap: word, exit_vwap: word, gross: AMOUNT, fees: AMOUNT, fees_estimated: AMOUNT, net: AMOUNT, premium: AMOUNT,
  return_on_premium_pct: word, gross_return_on_premium_pct: word, first_entry: text, last_exit: text, hold_s: count,
}))
const fields = {
  receipt_id: text, trade_id: text, revision: count, figures, account: text, book: z.enum(['LIVE', 'PAPER', 'DRY']),
  strategy: z.strictObject({ id: text, version: count, name: text }).nullable(), config_version: count,
}
const state = <S extends 'PROVISIONAL' | 'FINAL' | 'VOID'>(status: S) => z.strictObject({ ...fields, status: z.literal(status) })
const receipt = contractSchema<Receipt>()(z.discriminatedUnion('status', [
  state('PROVISIONAL'), state('FINAL'), state('VOID'), z.strictObject({ ...fields, status: z.literal('REVISED'), before: figures }),
]))
const history = contractSchema<ReceiptHistory>()(z.strictObject({ revisions: z.array(receipt) }))

export interface TradeRecordEngine {
  readonly timeline: (tradeId: string) => Promise<Answer<TradeTimeline>>
  readonly receipts: (receiptId: string) => Promise<Answer<ReceiptHistory>>
}

/** The engine's record of a trade, or null in a browser, where there is no engine. */
export function tradeRecordEngine(inside: () => boolean = insideApp, transport?: Transport): TradeRecordEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    timeline: (tradeId) => bridge.query('trades.timeline', { trade_id: tradeId }, timeline),
    receipts: (receiptId) => bridge.query('receipts.get', { receipt_id: receiptId }, history),
  }
}
