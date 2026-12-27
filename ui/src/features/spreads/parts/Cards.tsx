import type { ReactNode } from 'react'
import type { Spreads } from '@/data/spreads'
import { pnlTone } from '@/shared/tone'
import { isPaused } from '../logic/book'
import { money, signed } from '../logic/format'
import styles from './Cards.module.css'
type Tone = 'good' | 'bad' | 'gold' | 'muted' | 'info'
function Card({ label, value, tone, children }: { label: string; value: string; tone: Tone; children: ReactNode }) {
  return <div className={styles.card}><span className={styles.label}>{label}</span><strong className={styles.value} data-tone={tone}>{value}</strong><span className={styles.sub}>{children}</span></div>
}
const toneOf = (n: number): Tone => { const t = pnlTone(n); return t === 'good' ? 'good' : t === 'bad' ? 'bad' : 'muted' }
/**
 * The four numbers to read first, as in V1: what is open (and whether every one has its exit rules), what it is worth now, what closed today, and what waits at the broker.
 * A total is shown only in one currency: with more than one it is a dash, never a sum across currencies.
 */
export function Cards({ s }: { s: Spreads }) {
  const k = s.kpis
  const cur = k.currency
  const armed = s.open.filter((o) => o.exits.armed).length
  // While a spread closes, and in a dry run, its rules are paused and not missing.
  const missing = s.open.filter((o) => !o.exits.armed && !isPaused(o)).length
  return (
    <div className={styles.cards} role="group" aria-label="Headline figures">
      <Card label="Open spreads" value={String(k.open)} tone="info">
        {k.open === 0 ? 'nothing open' : <>{String(armed)} with exit rules{missing > 0 ? <> · <b>{String(missing)} MISSING</b></> : null}</>}
      </Card>
      <Card label="Unrealized P/L" value={cur === null ? '—' : signed(k.unrealized, cur)} tone={cur === null ? 'muted' : toneOf(k.unrealized)}>{cur === null ? 'risk —' : `at risk ${money(k.at_risk, cur)}`}</Card>
      <Card label="Closed today" value={String(k.closed_today)} tone="gold">{cur === null ? 'P/L —' : `P/L ${signed(k.closed_today_pnl, cur)}`}</Card>
      <Card label="Working orders" value={String(s.working.length)} tone={s.working.length > 0 ? 'gold' : 'muted'}>{s.working.length === 0 ? 'none pending' : 'pending fill'}</Card>
    </div>
  )
}
