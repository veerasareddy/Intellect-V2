import type { Spreads } from '@/data/spreads'
import { GrowthChart } from '@/shared/GrowthChart'
import { Panel } from '@/shared/Panel'
import { biasText, closeReason, money } from '../logic/format'
import { AccountStats } from './AccountStats'
import { Splits } from './Splits'
import styles from './Account.module.css'
/** The spreads account over the days chosen: the booked-P&L curve, the twelve figures, where the result came from. Dry runs and provisional receipts are left out and named. */
export function AccountPanel({ s }: { s: Spreads }) {
  const cur = s.kpis.currency
  const a = s.account
  return (
    <Panel title="Spreads account" headerRight={<span>booked, net of fees</span>}>
      {cur !== null && a.curve.length > 0 ? <GrowthChart title="Booked P&L, net of fees" seed={0} balances={a.curve.map((p) => p.total)} currency={cur} /> : <p className={styles.note}>{cur === null ? 'The spreads are in more than one currency, so no total is added up.' : 'The curve starts with the first closed spread in these days.'}</p>}
      <AccountStats grid={a.grid} currency={cur} />
      <Splits title="By direction" currency={cur} rows={a.by_direction.map((r) => ({ label: biasText(r.direction), trades: r.trades, win_rate: r.win_rate, net: r.net }))} />
      <Splits title="By structure" currency={cur} rows={s.stats.by_structure.map((r) => ({ label: r.label, trades: r.trades, win_rate: r.win_rate, net: r.net }))} />
      <Splits title="By how it closed" currency={cur} rows={s.stats.exits.flatMap((e) => (e.avg_net === null ? [] : [{ label: closeReason(e.reason), trades: e.count, win_rate: null, net: e.avg_net * e.count }]))} />
      <Splits title="By width" currency={cur} rows={a.by_width.map((r) => ({ label: `${money(r.width, cur ?? 'USD')} wide`, trades: r.trades, win_rate: r.win_rate, net: r.net }))} />
    </Panel>
  )
}
