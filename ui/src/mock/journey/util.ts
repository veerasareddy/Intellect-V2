// Small null-safe helpers the journey cards share, so each card reads as what it shows.
import { contractShort, parseContractId } from '@engine/contract/contractId'
import type { TimelineEvent } from '@engine/contract/live'
import { instrument } from '@engine/fixtures/instruments'
import type { ChipTone } from './types'
export type Payload = Record<string, unknown>
export interface Fill { ts: number; qty: number; px: number }
export const n = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null)
export const s = (v: unknown): string | null => (typeof v === 'string' ? v : null)
export const words = (code: string): string => code.toLowerCase().replace(/_/g, ' ').replace(/^\w/, (c) => c.toUpperCase())
export const last = <T>(xs: readonly T[]): T | undefined => xs[xs.length - 1]
/** a - b, or unknown when either is unknown. */
export const diff = (a: number | null, b: number | null | undefined): number | null => (a === null || b === null || b === undefined ? null : a - b)
/** Positive reads good, negative bad, zero or unknown has no colour. */
export const signTone = (x: number | null): ChipTone | undefined => (x === null || x === 0 ? undefined : x > 0 ? 'good' : 'bad')
export const cardTone = (x: number | null): 'ok' | 'bad' | 'info' => (x === null || x === 0 ? 'info' : x > 0 ? 'ok' : 'bad')
/** The currency an instrument is quoted in, from the contract it trades. USD only when there is no contract at all. */
export const currencyOf = (contract: string | null): string => (contract ? instrument(parseContractId(contract).symbol).currency : 'USD')
/** "SPX 5970C": the symbol, strike and side, as the engine writes them for people. */
export const shortContract = (contract: string | null): string | null => (contract ? contractShort(contract) : null)
export function fills(events: readonly TimelineEvent[], side: 'BUY' | 'SELL'): Fill[] {
  return events.filter((e) => e.type === 'ExecutionConfirmed' && e.data.side === side).map((e) => ({ ts: e.ts, qty: n(e.data.qty) ?? 0, px: (n(e.data.px) ?? 0) / 1e6 }))
}
export const quantity = (xs: readonly Fill[]): number => xs.reduce((a, f) => a + f.qty, 0)
export function vwap(xs: readonly Fill[]): number | null {
  const q = quantity(xs)
  return q ? xs.reduce((a, f) => a + f.px * f.qty, 0) / q : null
}
export const firstTs = (events: readonly TimelineEvent[], pick: (e: TimelineEvent) => boolean): number | null => events.find(pick)?.ts ?? null
export const money2 = (v: number, currency: string): string => new Intl.NumberFormat('en-US', { style: 'currency', currency, minimumFractionDigits: 2 }).format(v)
