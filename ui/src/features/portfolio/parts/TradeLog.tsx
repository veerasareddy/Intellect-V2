import { useState } from 'react'
import type { PortfolioTrade } from '@/data/portfolio'
import { DirectionChip } from '@/shared/DirectionChip'
import { formatHold } from '@/shared/duration'
import { exitView } from '@/shared/exits'
import { etDateTime } from '@/shared/etTime'
import { formatMoney } from '@/shared/money'
import { Icon } from '@/shared/Icon'
import { PnlPill } from '@/shared/PnlPill'
import { TradeLink } from '@/shared/TradeLink'
import { TradeStudyDialog } from '../study/TradeStudyDialog'
import styles from './TradeLog.module.css'
const COLUMNS = ['#', 'Contract', 'Strategy', 'Dir', 'Qty', 'Entry', 'Exit', 'P/L', '%', 'Entered (ET)', 'Held', 'Broker', 'Closed by', 'Study'] as const
const money = (n: number | null, currency: string | null): string => (n === null ? '—' : formatMoney(n, currency))
const percent = (n: number | null): string => (n === null ? '—' : `${n > 0 ? '+' : ''}${n.toFixed(1)}%`)
function Row({ t, onStudy }: { t: PortfolioTrade; onStudy: (id: string) => void }) {
  const exit = exitView(t.exit_reason)
  return (
    <tr>
      <td className={styles.ref}><TradeLink id={t.trade_id} /><span className={styles.book}>{t.book}</span></td>
      <td className={styles.contract}>{t.contract}</td>
      <td className={styles.strategy}>{t.strategy}</td>
      <td><DirectionChip direction={t.direction} words="option" /></td>
      <td className={styles.num}>{t.qty}</td>
      <td className={styles.num}>{money(t.entry_price, t.currency)}</td>
      <td className={styles.num}>{money(t.exit_price, t.currency)}</td>
      <td className={styles.num}><PnlPill pnl={t.pnl} text={formatMoney(t.pnl, t.currency, { sign: true })} /></td>
      <td className={styles.pct} data-tone={t.return_pct === null ? 'none' : t.return_pct > 0 ? 'good' : t.return_pct < 0 ? 'bad' : 'none'}>{percent(t.return_pct)}</td>
      <td className={styles.when}>{etDateTime(t.entered_at, { zone: false })}</td>
      <td className={styles.when}>{formatHold(t.hold_seconds)}</td>
      <td className={styles.broker}>{t.venue}</td>
      <td className={styles.exit}><span aria-hidden="true">{exit.icon}</span> {exit.label}</td>
      <td className={styles.study}><button type="button" className={styles.brain} aria-label={`Study trade ${t.trade_id}: how it was taken`} title="How was this trade taken? See it on the charts." onClick={() => { onStudy(t.trade_id) }}><Icon name="brain" size={18} /></button></td>
    </tr>
  )
}
export function TradeLog({ trades }: { trades: readonly PortfolioTrade[] }) {
  const [studying, setStudying] = useState<string | null>(null)
  return (
    <div className={styles.wrap}>
      <table className={styles.table}>
        <thead><tr>{COLUMNS.map((c) => <th key={c} scope="col">{c}</th>)}</tr></thead>
        <tbody>{trades.map((t) => <Row key={`${t.trade_id}:${t.receipt_status}`} t={t} onStudy={setStudying} />)}</tbody>
      </table>
      {studying === null ? null : <TradeStudyDialog tradeId={studying} onClose={() => { setStudying(null) }} />}
    </div>
  )
}
