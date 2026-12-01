import type { Spreads } from '@/data/spreads'
import { money, signed } from '../logic/format'
import { pnlTone } from '@/shared/tone'
import styles from './Kpis.module.css'
interface ItemProps { readonly label: string; readonly value: string; readonly sub: string; readonly tone?: 'good' | 'bad' | 'gold' | 'muted' }
function Item({ label, value, sub, tone = 'gold' }: ItemProps) {
  return <div className={styles.item}><span className={styles.label}>{label}</span><span className={styles.line}><strong className={styles.value} data-tone={tone}>{value}</strong><span className={styles.sub}>{sub}</span></span></div>
}
const toneOf = (n: number): 'good' | 'bad' | 'muted' => { const t = pnlTone(n); return t === 'good' ? 'good' : t === 'bad' ? 'bad' : 'muted' }
/** Four headline figures on one slim line. A total is shown only in one currency: with more than one it is a dash, never a sum across currencies. */
export function Kpis({ s }: { s: Spreads }) {
  const k = s.kpis
  const cur = k.currency
  return (
    <div className={styles.strip} role="group" aria-label="Headline figures">
      <Item label="Open spreads" value={String(k.open)} sub={cur === null ? 'risk —' : `at risk ${money(k.at_risk, cur)}`} />
      <Item label="Unrealized P/L" value={cur === null ? '—' : signed(k.unrealized, cur)} sub={k.open === 0 ? 'nothing open' : 'on open spreads'} tone={cur === null ? 'muted' : toneOf(k.unrealized)} />
      <Item label="Closed today" value={String(k.closed_today)} sub={cur === null ? 'P/L —' : `P/L ${signed(k.closed_today_pnl, cur)}`} />
      <Item label="Working orders" value={String(s.working.length)} sub={s.working.length === 0 ? 'none pending' : 'waiting for the broker'} tone={s.working.length > 0 ? 'gold' : 'muted'} />
    </div>
  )
}
