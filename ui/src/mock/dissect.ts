// A trade's story as numbered steps in phases, from the signal to the settled receipt. Stand-in for
// the Rust projector (REQ-UI-039): every journal event of the trade is one step, and the decision's
// gates open the story. Times are instants; each step carries the delay from the one before it.
import type { DecisionView, TimelineEvent } from '@engine/contract/live'
type Tone = 'ok' | 'bad' | 'warn' | 'info'
type Facts = readonly (readonly [string, string])[]
export interface Step { ts: number; title: string; facts: Facts; tone: Tone; bookkeeping: boolean }
type PhaseKey = 'signal' | 'gates' | 'plan' | 'entry' | 'protection' | 'exit' | 'accounting'
interface PhaseDef { key: PhaseKey; title: string; icon: string }
const PHASES: readonly PhaseDef[] = [
  { key: 'signal', title: 'Scanner signal', icon: '📡' },
  { key: 'gates', title: 'Decision gates', icon: '✅' },
  { key: 'plan', title: 'Trade planned', icon: '📝' },
  { key: 'entry', title: 'Entry order and fills', icon: '⚡' },
  { key: 'protection', title: 'Protection and shield', icon: '🛡' },
  { key: 'exit', title: 'Exit', icon: '🏁' },
  { key: 'accounting', title: 'Fees, receipt and wealth', icon: '🧾' },
]
type Payload = Record<string, unknown>
const text = (v: unknown): string => (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean' ? String(v) : '—')
const px = (v: unknown): string => (typeof v === 'number' ? (v / 1e6).toFixed(2) : '—')
const upper = (v: unknown): string => text(v).toUpperCase()
const amount = (line: unknown, side: 'dr' | 'cr'): number => {
  if (typeof line !== 'object' || line === null) return 0
  const value = (line as Payload)[side]
  return typeof value === 'number' ? value : 0
}
const sumSide = (lines: unknown, side: 'dr' | 'cr'): number => (Array.isArray(lines) ? lines.reduce((n: number, l: unknown) => n + amount(l, side), 0) : 0)
const STATE_PHASE: Readonly<Record<string, PhaseKey>> = { ENTRY_WORKING: 'entry', OPEN: 'entry', EXITING: 'exit', FLAT_PENDING_FINAL: 'exit', CLOSED_FINAL: 'accounting', ABANDONED: 'exit' }
const LEDGER_PHASE: Readonly<Record<string, PhaseKey>> = { BUY: 'entry', SELL: 'exit' }
interface Classified { phase: PhaseKey; title: string; facts: Facts; tone: Tone }
/** What an order is for, by order id (ENTRY, PROTECT, EXIT), learned from the order-created events. */
type Roles = ReadonlyMap<string, string>
type Handler = (d: Payload, roles: Roles, e: TimelineEvent) => Classified
const phaseOfOrder = (d: Payload, roles: Roles): PhaseKey => {
  const role = roles.get(text(d.order))
  return role === 'ENTRY' ? 'entry' : role === 'EXIT' ? 'exit' : 'protection'
}
const planned: Handler = (d) => ({ phase: 'plan', title: 'Trade planned', tone: 'info', facts: [['Contract', text(d.contract)], ['Quantity', text(d.qty)], ['Origin', text(d.origin)], ['Management', text(d.policy)], ['Shield', text(d.shield)], ['Target', typeof d.target_pct === 'number' ? `${String(Math.round(d.target_pct * 100))}% of premium` : '—'], ['Config version', `v${text(d.config_version)}`]] })
const orderCreated: Handler = (d, roles) => {
  const phase = phaseOfOrder(d, roles)
  return { phase, title: `${phase === 'entry' ? 'Entry' : phase === 'exit' ? 'Exit' : 'Protective'} order created: ${text(d.side)} ${text(d.qty)}`, tone: 'info', facts: [['Role', text(d.role)], ['Side', text(d.side)], ['Type', text(d.type)], ['Quantity', text(d.qty)], ['Limit', d.type === 'MKT' ? 'market' : px(d.limit)], ['Order', text(d.order)]] }
}
const orderState: Handler = (d, roles) => ({ phase: phaseOfOrder(d, roles), title: `Order ${text(d.state)}`, tone: /REJECT|CANCEL/.test(upper(d.state)) ? 'warn' : 'info', facts: [['Order', text(d.order)], ['State', text(d.state)], ['Reason', text(d.reason)]] })
const fill: Handler = (d) => ({ phase: d.side === 'BUY' ? 'entry' : 'exit', title: `Fill: ${text(d.side)} ${text(d.qty)} at ${px(d.px)}`, tone: 'ok', facts: [['Side', text(d.side)], ['Quantity', text(d.qty)], ['Price', px(d.px)], ['Execution', text(d.exec)], ['Order', text(d.order)]] })
const ledger: Handler = (d) => {
  const balanced = sumSide(d.lines, 'dr') === sumSide(d.lines, 'cr')
  return { phase: LEDGER_PHASE[upper(d.kind)] ?? 'accounting', title: `Ledger entry: ${text(d.kind)}`, tone: balanced ? 'info' : 'bad', facts: [['Kind', text(d.kind)], ['Entry', text(d.entry)], ['Debits', px(sumSide(d.lines, 'dr'))], ['Credits', px(sumSide(d.lines, 'cr'))], ['Balanced', balanced ? 'yes' : 'NO']] }
}
const fees: Handler = (d) => ({ phase: 'accounting', title: 'Fees reported', tone: 'info', facts: [['Commission', px(d.commission)], ['Exchange fees', px(d.exchange)]] })
const tradeState: Handler = (d) => ({ phase: STATE_PHASE[upper(d.state)] ?? 'accounting', title: `Trade is ${text(d.state)}`, tone: d.state === 'ABANDONED' ? 'warn' : 'info', facts: [['State', text(d.state)], ['Reason', text(d.reason)]] })
const shield: Handler = (d) => ({ phase: 'protection', title: `Shield ${text(d.rule)}`, tone: 'info', facts: [['Rule', text(d.rule)], ['Target', px(d.px)], ['Price source', text(d.price_src)]] })
const ladder: Handler = (d) => ({ phase: 'protection', title: `Exit ladder: ${text(d.step)}`, tone: 'warn', facts: [['Step', text(d.step)], ['Price', d.px === undefined ? '—' : px(d.px)], ['Reason', text(d.reason ?? d.note)]] })
const protection: Handler = (d) => ({ phase: 'protection', title: 'Protective target set', tone: 'info', facts: [['Target', px(d.px)], ['Reason', text(d.reason)]] })
const policy: Handler = (d) => ({ phase: 'protection', title: `Management changed to ${text(d.policy)}`, tone: 'warn', facts: [['Policy', text(d.policy)]] })
const flat: Handler = () => ({ phase: 'exit', title: 'Broker confirms the position is flat', tone: 'ok', facts: [['Broker position', '0']] })
const receipt: Handler = (d) => ({ phase: 'accounting', title: `Receipt ${text(d.status)}`, tone: 'info', facts: [['Receipt', text(d.receipt)], ['Revision', text(d.revision)], ['Status', text(d.status)], ['Gross', px(d.gross)], ['Fees', px(d.fees)], ['Net', px(d.net)]] })
const decisionRecorded: Handler = (d) => ({ phase: 'gates', title: `Decision recorded: ${text(d.outcome)}`, tone: d.outcome === 'APPROVED' ? 'ok' : 'bad', facts: [['Outcome', text(d.outcome)], ['Reason', text(d.reason)], ['VOG', text(d.vog)]] })
const wealth: Handler = (d) => ({ phase: 'accounting', title: `Wealth posting: ${text(d.kind)}`, tone: 'info', facts: [['Kind', text(d.kind)], ['Amount', px(d.amount)], ['Plan', text(d.plan)]] })
const HANDLERS: Readonly<Record<string, Handler>> = {
  TradePlanned: planned, OrderCreated: orderCreated, OrderStateChanged: orderState, ExecutionConfirmed: fill, LedgerEntryPosted: ledger, CommissionReported: fees,
  TradeStateChanged: tradeState, ShieldStateChanged: shield, StopLadder: ladder, ProtectionChanged: protection, PolicyChanged: policy, BrokerPositionQueried: flat,
  ReceiptIssued: receipt, WealthPosted: wealth, DecisionRecorded: decisionRecorded,
}
/** Where an event belongs and how it reads. An event this table does not know is still a step, shown under its own name. */
const classify = (e: TimelineEvent, roles: Roles): Classified => (HANDLERS[e.type] ?? ((_d, _r, ev) => ({ phase: 'accounting' as const, title: ev.type, tone: 'info' as const, facts: [['Detail', ev.text]] as Facts })))(e.data, roles, e)
/** The gates run before anything is planned or sent, so they all carry the decision's own time; how long each took is a fact of the step. */
function decisionSteps(d: DecisionView, trigger: string | null): { phase: PhaseKey; step: Step }[] {
  const info = (title: string, facts: Facts, tone: Tone = 'info'): Step => ({ ts: d.ts, title, facts, tone, bookkeeping: false })
  const out: { phase: PhaseKey; step: Step }[] = [{ phase: 'signal', step: info(`Signal from ${d.source}`, [['Scanner', d.source], ['Lane', d.lane], ['Contract', d.contract ?? '—'], ['Side', d.direction], ['Trigger', trigger ?? '—']]) }]
  d.gates.forEach((g, i) => {
    const values = Object.entries(g.values).map(([k, v]) => [k.replace(/_/g, ' '), Array.isArray(v) ? v.map(text).join(', ') || '—' : text(v)] as const)
    const took = d.traceUs[g.gate]
    out.push({ phase: 'gates', step: info(`Gate ${String(i + 1)}: ${g.gate.replace(/_/g, ' ')} ${g.result}`, [...values, ...(took === undefined ? [] : [['Checked after', `${String(took)} µs`] as const])], g.result === 'PASS' ? 'ok' : g.result === 'FAIL' ? 'bad' : 'info') })
  })
  out.push({ phase: 'gates', step: info(`Decision: ${d.outcome}`, [['Outcome', d.outcome], ['Reason', d.reasonCode ?? '—'], ['VOG', d.vog ?? '—'], ['Total', d.traceUs.total === undefined ? '—' : `${String(d.traceUs.total)} µs`]], d.outcome === 'APPROVED' ? 'ok' : 'bad') })
  return out
}
export interface StoryStep extends Step { n: number; phase: PhaseKey }
export interface Dissection { phases: readonly PhaseDef[]; steps: StoryStep[] }
const BOOKKEEPING = new Set(['OrderStateChanged', 'LedgerEntryPosted'])
/** Only what the journal recorded: a fact with no value is left out, not shown as a dash. */
const recorded = (facts: Facts): Facts => facts.filter(([, value]) => value !== '—')
/** Every step of the trade in the order it happened, numbered from 1, each tagged with its phase. */
export function buildDissection(events: readonly TimelineEvent[], decision: DecisionView | null, trigger: string | null): Dissection {
  const roles = new Map<string, string>()
  for (const e of events) if (e.type === 'OrderCreated') roles.set(text(e.data.order), text(e.data.role))
  const all = [
    ...(decision ? decisionSteps(decision, trigger) : []),
    ...events.filter((e) => !(decision && e.type === 'DecisionRecorded')).map((e) => { const c = classify(e, roles); return { phase: c.phase, step: { ts: e.ts, title: c.title, facts: c.facts, tone: c.tone, bookkeeping: BOOKKEEPING.has(e.type) } } }),
  ].map((item, index) => ({ ...item, index })).sort((a, b) => a.step.ts - b.step.ts || a.index - b.index)
  const steps = all.map((item, i) => ({ ...item.step, facts: recorded(item.step.facts), phase: item.phase, n: i + 1 }))
  return { phases: PHASES.filter((p) => steps.some((x) => x.phase === p.key)), steps }
}
