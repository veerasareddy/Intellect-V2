// The trade as numbered stages: the signal and each gate of its decision, then the plan, each order
// and the receipt, from what the engine recorded.
import type { DecisionDetail, JournalEvent, JudgedGate, JudgedNode, Receipt, ReceiptFigures } from '@/contract/types'
import { percentWritten, plainWord } from '@/shared/decimal'
import { etClockMs } from '@/shared/etTime'
import { amountText } from '../logic/tradeWords'
import { currencyIn } from '../logic/values'
import { conditionName, gateLabel, valueRows } from '../logic/words'
import { factLines, factOf, rolesOf } from './steps'
import type { Card, Check, Tone } from './view'

const bare = { ts: null, chips: [], checks: [], math: [], callouts: [] } as const
const capital = (words: string): string => words.replace(/^\w/, (c) => c.toUpperCase())
const PASSED = { PASS: true, FAIL: false, SKIP: null, NOT_EVALUATED: null } as const
const TONE: Readonly<Record<JudgedGate['verdict'], Tone>> = { PASS: 'ok', FAIL: 'bad', SKIP: 'info' }

/** The conditions of a tree without its groups, each with the engine's reason or what it compared. */
const checks = (nodes: readonly JudgedNode[], currency: string | null): readonly Check[] => nodes.flatMap((node) => {
  if (!('type' in node)) return []
  const compared = valueRows(node.values, currency).map(([name, value]) => `${name} ${value}`).join(' · ')
  return [{ label: conditionName(node.type, node.on, node.frame), ok: PASSED[node.result], detail: node.reason ?? compared }]
})

const folds = (gate: JudgedGate, ended: string | null): Card['fold'] => {
  if (gate.verdict === 'FAIL' || gate.gate === ended) return undefined
  return gate.verdict === 'PASS' ? 'passed' : 'unused'
}

function decisionCards(decision: DecisionDetail, currency: string | null): readonly Card[] {
  const signal: Card = {
    ...bare, key: 'signal', icon: '📡', title: 'Scanner signal', ts: decision.at, tone: 'ok', checks: checks(decision.signal, currency),
    chips: [
      { label: 'Scanner', value: decision.scanner?.name ?? '—' }, { label: 'Strategy', value: decision.strategy?.name ?? '—' },
      { label: 'Instrument', value: decision.instrument }, { label: 'Side', value: decision.side === 'CALL' ? 'Call' : 'Put' },
    ],
  }
  const gates = decision.gates.map((gate): Card => {
    const money = currencyIn(Object.values(gate.values)) ?? currency
    return {
      ...bare, key: gate.gate, icon: '🚦', title: gateLabel(gate.gate), tone: TONE[gate.verdict], checks: checks(gate.conditions, money),
      math: valueRows(gate.values, money).map(([label, value]) => ({ label, value })), fold: folds(gate, decision.ended_by?.gate ?? null),
    }
  })
  return [signal, ...gates]
}

const ORDERS = [
  { role: 'ENTRY', title: 'Entry order', icon: '🟢' }, { role: 'PROTECT', title: 'Protection order', icon: '🛡' }, { role: 'EXIT', title: 'Exit order', icon: '🏁' },
] as const
const FILLS = new Set(['ExecutionConfirmed', 'ExecutionCorrected'])
const FAILED = new Set(['OrderRejected', 'OrderNotSent', 'OrderNotAccepted', 'OrderUnknown'])

const why = (event: JournalEvent): readonly string[] => {
  const reason = event.reject?.message ?? factOf(event, 'reason')
  return FAILED.has(event.event) && reason !== null ? [reason] : []
}

/** One card for all the orders of one purpose: what was asked, each fill, and what went wrong. */
function orderCard(events: readonly JournalEvent[], roles: ReadonlyMap<string, string>, kind: (typeof ORDERS)[number], currency: string | null): readonly Card[] {
  const own = events.filter((e) => e.order_id !== null && roles.get(e.order_id) === kind.role)
  const first = own[0]
  if (first === undefined) return []
  const fills = own.filter((e) => FILLS.has(e.event))
  const failed = own.some((e) => FAILED.has(e.event))
  return [{
    ...bare, key: kind.role, icon: kind.icon, title: kind.title, ts: first.at, tone: fills.length > 0 ? 'ok' : failed ? 'bad' : 'info',
    chips: factLines(first.facts, currency).filter((f) => f.label !== 'Role'),
    math: fills.map((e) => ({ label: `${e.event === 'ExecutionCorrected' ? 'Corrected fill' : 'Fill'} at ${etClockMs(e.at)}`, value: `${factOf(e, 'qty') ?? '—'} at ${factOf(e, 'px', currency) ?? '—'}` })),
    callouts: own.flatMap(why),
  }]
}

function planCard(events: readonly JournalEvent[], currency: string | null): readonly Card[] {
  const planned = events.find((e) => e.event === 'TradePlanned')
  return planned === undefined ? [] : [{ ...bare, key: 'plan', icon: '📋', title: 'Trade planned', ts: planned.at, tone: 'info', chips: factLines(planned.facts, currency) }]
}

type Written = readonly (readonly [string, string])[]
const figureRows = (figures: ReceiptFigures): Written => [
  ['Gross', amountText(figures.gross)], ['Fees', amountText(figures.fees, false)], ['of them not yet reported', amountText(figures.fees_estimated, false)],
  ['Net', amountText(figures.net)], ['Premium paid', amountText(figures.premium, false)], ['Return on premium', percentWritten(figures.return_on_premium_pct)],
]

/** What the receipt says of itself. */
function said(receipt: Receipt): readonly string[] {
  if (receipt.status === 'PROVISIONAL') return ['The receipt is provisional: its figures may still change.']
  if (receipt.status === 'VOID') return ['This receipt is void: it is not counted in any figure.']
  return receipt.status === 'REVISED' ? ['The receipt was revised: a figure that changed stands with what it was before.'] : []
}

/** The latest revision, with its status. A revised one stands beside what it was. */
function receiptCard(receipts: readonly Receipt[]): readonly Card[] {
  const latest = [...receipts].sort((a, b) => a.revision - b.revision).at(-1)
  if (latest === undefined) return []
  const before = latest.status === 'REVISED' ? new Map(figureRows(latest.before)) : null
  const math = figureRows(latest.figures).map(([label, value]) => {
    const was = before?.get(label)
    return { label, value: was === undefined || was === value ? value : `${value} (before: ${was})` }
  })
  return [{
    ...bare, key: 'receipt', icon: '🧾', title: 'Receipt', tone: latest.status === 'FINAL' ? 'ok' : 'warn',
    chips: [{ label: 'Status', value: capital(plainWord(latest.status)) }, { label: 'Revision', value: String(latest.revision) }],
    math, callouts: said(latest),
  }]
}

export function cardsOf(events: readonly JournalEvent[], decision: DecisionDetail | null, receipts: readonly Receipt[], currency: string | null): readonly Card[] {
  const roles = rolesOf(events)
  return [
    ...(decision === null ? [] : decisionCards(decision, currency)),
    ...planCard(events, currency),
    ...ORDERS.flatMap((kind) => orderCard(events, roles, kind, currency)),
    ...receiptCard(receipts),
  ]
}
