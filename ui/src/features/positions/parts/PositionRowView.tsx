import type { Order, Position } from '@/contract/types'
import { quoteCame } from '@/data/positionsEngine'
import { useCommandLock } from '@/shared/locks'
import { TradeLink } from '@/shared/TradeLink'
import { useNow } from '@/shared/useNow'
import { exitWords } from '../logic/exit'
import {
  beforeClose, BOOK, contractName, money, percent, price, protectionBadge, protectionPlace, quoteAge, realMoney, routeText, RULE, toneOf, unconfirmed,
} from '../logic/words'
import { PnlBar } from './PnlBar'
import styles from './PositionRowView.module.css'

type Policy = Position['policy']
export interface RowHandlers {
  readonly pending: (trade: string) => boolean
  readonly old: boolean
  readonly unassigned: boolean
  readonly orders: readonly Order[]
  /** The New York date the engine says it is, as YYYYMMDD; null while unknown. */
  readonly today: string | null
  readonly onLimit: (trade: string) => void
  readonly onSell: (trade: string) => void
  readonly onPolicy: (position: Position, to: Policy) => void
}

const POLICY: Readonly<Record<Policy, string>> = {
  SYSTEM_MANAGED: 'System managed', PROTECTION_ONLY: 'Protection only', USER_MANAGED: 'You manage', UNRESOLVED: 'Unresolved',
}
const CHOICES: readonly Policy[] = ['SYSTEM_MANAGED', 'PROTECTION_ONLY', 'USER_MANAGED']
const COLUMNS = 12

function Shield({ p }: { p: Position }) {
  const s = p.shield
  if (s === null) return <span className={styles.dim}>{p.policy === 'USER_MANAGED' ? 'off (you manage)' : '—'}</span>
  const next = s.next === null ? '—' : `${RULE[s.next.rule]}${s.next.due_in_s === null ? '' : ` in ${String(s.next.due_in_s)}s`}`
  return (
    <span title={`Hard stop ${price(s.hard_stop_px)}`}>
      {s.shield === 'RAPID' ? 'Rapid' : 'Day'}<span className={styles.dim}> · {next}</span>
      {p.hard_stop_armed ? null : <span className={styles.flag}>NO HARD STOP</span>}
    </span>
  )
}

function Management({ p, busy, onPolicy }: { p: Position; busy: boolean } & Pick<RowHandlers, 'onPolicy'>) {
  const lock = useCommandLock()
  return (
    <select className={styles.policy} aria-label={`Management of ${p.trade_id}`} value={p.policy} {...lock(busy)}
      onChange={(e) => { const to = CHOICES.find((c) => c === e.target.value); if (to) onPolicy(p, to) }}>
      {p.policy === 'UNRESOLVED' ? <option value="UNRESOLVED" disabled>{POLICY.UNRESOLVED}</option> : null}
      {CHOICES.map((c) => <option key={c} value={c}>{POLICY[c]}</option>)}
    </select>
  )
}

/** How old the quote is now: its age when it came, and the time since. */
function useAge(quote: Position['quote']): number | null {
  const now = useNow(1000).getTime()
  const came = quoteCame(quote)
  return quote.age_ms === null || came === undefined ? quote.age_ms : quote.age_ms + Math.max(0, now - came)
}

function Cells({ p, old }: { p: Position; old: boolean }) {
  const age = quoteAge(useAge(p.quote))
  const badge = protectionBadge(p, old)
  const tone = toneOf(p.pnl)
  return (
    <>
      <td className={styles.num}>{p.side === 'SHORT' ? 'SHORT ' : ''}×{p.qty}</td>
      <td className={styles.num}>{price(p.avg_cost)}</td>
      <td className={styles.num}>
        {price(p.quote.bid)} <span className={styles.dim}>/ {price(p.quote.ask)}</span>
        <span className={styles.age} data-tone={old ? 'bad' : age.tone} title="Age of this quote">{old ? 'old' : age.text}</span>
      </td>
      <td className={styles.num}>{p.target === null ? '—' : <span className={styles.gold}>{price(p.target.px)}</span>}</td>
      <td className={styles.num} data-tone={tone}>{percent(p.pnl_pct)}{p.pnl_pct === null ? null : <PnlBar pct={Number(p.pnl_pct) * 100} />}</td>
      <td className={styles.num} data-tone={tone}>{money(p.pnl, { sign: true })}</td>
      <td><span className={styles.badge} data-tone={badge.tone} title={[badge.detail, protectionPlace(p)].filter(Boolean).join(' · ')}>{badge.text}</span></td>
    </>
  )
}

/** What the row cannot say in a word: why it is not covered, where the exit stands, what is not known. */
function notes(p: Position, { old, unassigned, orders, today }: Pick<RowHandlers, 'old' | 'unassigned' | 'orders' | 'today'>): { key: string; tone: 'bad' | 'warn'; text: string }[] {
  const badge = protectionBadge(p, old)
  const found: { key: string; tone: 'bad' | 'warn'; text: string }[] = []
  if (badge.tone === 'bad' || badge.tone === 'warn') found.push({ key: 'protection', tone: badge.tone, text: `Protection: ${badge.detail}` })
  if (p.exit !== null) {
    const exit = exitWords(p.exit, unassigned, orders)
    found.push({ key: 'exit', tone: exit.stuck ? 'bad' : 'warn', text: `Exit: ${exit.step}. ${exit.lines.join(' ')}` })
  }
  const mine = beforeClose(p, today)
  if (mine !== null) found.push({ key: 'close', tone: 'bad', text: mine })
  const doubt = unconfirmed(p)
  if (doubt !== null && !found.some((line) => line.text.includes(doubt))) found.push({ key: 'doubt', tone: 'warn', text: doubt })
  if (p.side === 'SHORT') found.push({ key: 'short', tone: 'bad', text: 'This position is short. Intellect never buys it back by itself: use Buy back.' })
  return found
}

/** One open position and what the owner can do with it. Its working orders are in the panel above. */
export function PositionRowView({ position: p, pending, onLimit, onSell, onPolicy, ...facts }: { position: Position } & RowHandlers) {
  const lock = useCommandLock()
  const busy = pending(p.trade_id)
  const { old } = facts
  const lines = notes(p, facts)
  const real = realMoney(p.route, p.book)
  return (
    <>
      <tr className={styles.row} data-tone={toneOf(p.pnl)}>
        <td><TradeLink id={p.trade_id} /><div className={styles.route} data-live={real}>{routeText(p.route)} · {BOOK[p.book]}</div></td>
        <td className={styles.contract}>{contractName(p)}{p.reconciling ? <span className={styles.flag}>RECONCILING</span> : null}</td>
        <Cells p={p} old={old} />
        <td className={styles.shield}><Shield p={p} /></td>
        <td><Management p={p} busy={busy} onPolicy={onPolicy} /></td>
        <td className={styles.actions}>
          <button type="button" {...lock(busy)} onClick={() => { onLimit(p.trade_id) }}>{p.side === 'SHORT' ? 'Buy back' : 'Limit'}</button>
          {p.side === 'SHORT' ? null : <button type="button" data-danger="true" {...lock(busy)} onClick={() => { onSell(p.trade_id) }}>Sell</button>}
        </td>
      </tr>
      {lines.length === 0 ? null : (
        <tr className={styles.notes}>
          <td colSpan={COLUMNS}>
            {lines.map((line) => <p key={line.key} data-tone={line.tone}>{line.text}</p>)}
          </td>
        </tr>
      )}
    </>
  )
}
