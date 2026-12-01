import type { Portfolio } from '@/data/portfolio'
import type { Positions } from '@/data/positions'
import type { Wealth } from '@/data/wealth'
import { formatMoney } from '@/shared/money'
export type Tone = 'good' | 'bad' | 'warn' | 'muted'
/** One figure of the day: what it is, how it reads, a note under it, and the page that owns it. */
export interface Figure { readonly key: string; readonly label: string; readonly value: string; readonly note: string | null; readonly tone: Tone; readonly to: string }
const tone = (v: number): Tone => (v > 0 ? 'good' : v < 0 ? 'bad' : 'muted')
/** Today's result on the linked accounts: added only when they share a currency, never across currencies; the currency it is in, and how many were left out. */
export function todayPnl(portfolio: Portfolio | null): { amount: number; currency: string; left: number } | null {
  const linked = portfolio?.accounts.filter((a) => a.linked && a.today_pnl !== null) ?? []
  const first = linked[0]
  if (first === undefined) return null
  const same = linked.filter((a) => a.currency === first.currency)
  return { amount: same.reduce((s, a) => s + (a.today_pnl ?? 0), 0), currency: first.currency, left: linked.length - same.length }
}
function lossFigure(today: ReturnType<typeof todayPnl>, limit: number | null): Figure {
  const base = { key: 'loss', label: 'Daily loss used', to: 'portfolio-risk' } as const
  if (today === null || limit === null) return { ...base, value: '—', note: 'not known yet', tone: 'muted' }
  if (limit <= 0) return { ...base, value: formatMoney(Math.max(0, -today.amount), today.currency), note: 'no daily limit is set', tone: 'muted' }
  const used = Math.max(0, -today.amount)
  const share = used / limit
  return { ...base, value: `${formatMoney(used, today.currency)} of ${formatMoney(limit, today.currency, { whole: true })}`, note: `${String(Math.round(share * 100))}% of the limit`, tone: share >= 1 ? 'bad' : share >= 0.75 ? 'warn' : 'muted' }
}
const dash = (key: string, label: string, to: string): Figure => ({ key, label, value: '—', note: null, tone: 'muted', to })
function resultFigure(today: ReturnType<typeof todayPnl>): Figure {
  if (today === null) return { ...dash('today', "Today's result", 'portfolio-risk'), note: 'no linked account' }
  return { key: 'today', label: "Today's result", value: formatMoney(today.amount, today.currency, { sign: true }), note: today.left > 0 ? `${String(today.left)} account in another currency left out` : 'on the linked accounts', tone: tone(today.amount), to: 'portfolio-risk' }
}
function openFigure(positions: Positions | null, currency: string | null): Figure {
  const sum = positions?.summary
  if (sum === undefined) return dash('open', 'Open P/L now', 'positions')
  return { key: 'open', label: 'Open P/L now', value: formatMoney(sum.net_pnl, currency, { sign: true }), note: sum.positions === 0 ? 'nothing open' : 'at the bid', tone: tone(sum.net_pnl), to: 'positions' }
}
function countFigures(positions: Positions | null, portfolio: Portfolio | null): readonly [Figure, Figure, Figure] {
  const sum = positions?.summary
  const held: Figure = sum === undefined ? dash('positions', 'Open positions', 'positions') : { key: 'positions', label: 'Open positions', value: String(sum.positions), note: sum.positions === 0 ? null : `${String(sum.covered)} of ${String(sum.positions)} protected`, tone: sum.positions > 0 && sum.covered < sum.positions ? 'warn' : 'muted', to: 'positions' }
  const orders: Figure = sum === undefined ? dash('orders', 'Working orders', 'positions') : { key: 'orders', label: 'Working orders', value: String(sum.working_orders), note: null, tone: 'muted', to: 'positions' }
  const spreads: Figure = portfolio === null ? dash('spreads', 'Open spreads', 'spread-manager') : { key: 'spreads', label: 'Open spreads', value: String(portfolio.spreads.open), note: null, tone: 'muted', to: 'spread-manager' }
  return [held, orders, spreads]
}
function weekFigure(wealth: Wealth | null): Figure {
  if (wealth === null) return dash('week', 'Plan week', 'wealth')
  const w = wealth.week
  return { key: 'week', label: 'Plan week', value: `${String(Math.round(w.pct))}%`, note: `${wealth.plan} · ${formatMoney(w.pnl, wealth.currency, { sign: true })} of ${formatMoney(w.target, wealth.currency, { whole: true })}`, tone: 'muted', to: 'wealth' }
}
/** The day at a glance (REQ-UI-012): today's result, what is open and working, how much of the daily loss limit is used, and where the plan week stands, each linking to the page that owns it. A figure not known is a dash. */
export function todayFigures(positions: Positions | null, portfolio: Portfolio | null, wealth: Wealth | null): Figure[] {
  const today = todayPnl(portfolio)
  const currency = today?.currency ?? positions?.positions[0]?.currency ?? null
  return [resultFigure(today), openFigure(positions, currency), lossFigure(today, portfolio?.risk.daily_loss_limit ?? null), ...countFigures(positions, portfolio), weekFigure(wealth)]
}
