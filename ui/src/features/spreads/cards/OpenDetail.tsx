import type { OpenSpread } from '@/data/spreads'
import { money, netText } from '../logic/format'
import { PayoffChart } from '../ticket/PayoffChart'
import { CloseControls } from './CloseControls'
import { ExitControls } from './ExitControls'
import { LiveLegs } from './LiveLegs'
import styles from './OpenDetail.module.css'
export interface RowActions {
  readonly busy: boolean
  readonly problemFor: (key: string) => string | null
  readonly saveExits: (id: string, takeProfit: number, stopLoss: number) => void
  readonly closeAt: (id: string, net: string) => void
  readonly closeNow: (s: OpenSpread) => void
}
const points = (n: number | null): string => (n === null ? '—' : n.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 }))
function Facts({ s }: { s: OpenSpread }) {
  const rows: readonly (readonly [string, string])[] = [
    ['Entry', netText(s.entry_net, s.credit, s.currency)], [`${s.symbol} now`, points(s.spot)], ['Break-even', s.breakevens.length === 0 ? '—' : s.breakevens.map(points).join(' / ')],
    ['Max loss', money(s.max_loss, s.currency)], ['Max profit', s.max_profit === null ? 'Not capped' : money(s.max_profit, s.currency)], ['Plan', s.wealth_plan ?? '—'],
  ]
  return <dl className={styles.facts}>{rows.map(([k, v]) => <div key={k}><dt>{k}</dt><dd>{v}</dd></div>)}</dl>
}
/** What opens under a row: every leg live, the numbers that matter, the exit rules to edit, and the two ways to close. */
export function OpenDetail({ s, actions }: { s: OpenSpread; actions: RowActions }) {
  return (
    <div className={styles.detail}>
      <div className={styles.top}>
        <div className={styles.legs}><LiveLegs legs={s.legs} currency={s.currency} name={s.trade_id} position /></div>
        <div className={styles.side}>
          <Facts s={s} />
          <PayoffChart points={s.payoff} spot={s.spot} breakevens={s.breakevens} currency={s.currency} maxProfit={s.max_profit} maxLoss={s.max_loss} />
        </div>
      </div>
      <div className={styles.controls}>
        <ExitControls s={s} busy={actions.busy || s.state !== 'OPEN'} problem={actions.problemFor(s.trade_id)} onSave={(tp, sl) => { actions.saveExits(s.trade_id, tp, sl) }} />
        <CloseControls s={s} busy={actions.busy} problem={actions.problemFor(`${s.trade_id}:close`)} onCloseNow={() => { actions.closeNow(s) }} onCloseAt={(net) => { actions.closeAt(s.trade_id, net) }} />
      </div>
    </div>
  )
}
