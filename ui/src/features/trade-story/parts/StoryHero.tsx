import type { StoryHeader } from '@/data/decisions'
import { DirectionChip } from '@/shared/DirectionChip'
import { formatHold } from '@/shared/duration'
import { formatMoney } from '@/shared/money'
import { pnlTone } from '@/shared/tone'
import { TradeRef } from '@/shared/TradeRef'
import { StageChip } from './StageChip'
import styles from './StoryHero.module.css'
const money = (n: number | null, currency: string): string => (n === null ? '—' : formatMoney(n, currency))
function Pill({ label, value }: { label: string; value: string }) {
  return <div className={styles.pill}><span className={styles.label}>{label}</span><span className={styles.value}>{value}</span></div>
}
/** The whole trade in one line: what it was, how it ended, and the result. */
export function StoryHero({ header: h }: { header: StoryHeader }) {
  const tone = pnlTone(h.net_pnl)
  return (
    <header className={styles.hero} data-tone={tone}>
      <div className={styles.who}>
        <div className={styles.line}><TradeRef id={h.trade_id} large /><DirectionChip direction={h.direction} words="option" /><StageChip stage={h.state === 'CLOSED_FINAL' ? 'closed' : h.state.toLowerCase()} /></div>
        <div className={styles.contract}>{h.contract ?? '—'}</div>
        <div className={styles.result}>{h.result ?? 'Still working'}</div>
      </div>
      <div className={styles.pnl}>
        <div className={styles.amount} data-tone={tone}>{h.net_pnl === null ? '—' : formatMoney(h.net_pnl, h.currency, { sign: true })}</div>
        <div className={styles.pct}>{h.return_pct === null ? '' : `${h.return_pct > 0 ? '+' : ''}${h.return_pct.toFixed(1)}% on premium`}</div>
      </div>
      <div className={styles.pills}>
        <Pill label="Entry" value={money(h.entry_price, h.currency)} />
        <Pill label="Exit" value={money(h.exit_price, h.currency)} />
        <Pill label="Qty" value={String(h.qty)} />
        <Pill label="Held" value={formatHold(h.held_seconds)} />
        <Pill label="Book" value={h.book} />
        <Pill label="Receipt" value={h.receipt_status ?? '—'} />
      </div>
    </header>
  )
}
