import type { LadderRow } from '@/data/wealth'
import { Panel } from '@/shared/Panel'
import { money, whole } from '../logic/format'
import styles from './GrowthPlanTable.module.css'
type Mark = LadderRow['milestones'][number]
const GLYPH: Readonly<Record<Mark, string>> = { done: '🏆', current: '⚡', upcoming: '○' }
const MEANING: Readonly<Record<Mark, string>> = { done: 'reached', current: 'next', upcoming: 'not reached' }
function Target({ label, value, mark, currency }: { label: string; value: number; mark: Mark; currency: string }) {
  return <td className={styles.num} data-mark={mark}><span className={styles.glyph} role="img" aria-label={`${label} ${MEANING[mark]}`}>{GLYPH[mark]}</span>{whole(value, currency)}</td>
}
function Actual({ row, currency }: { row: LadderRow; currency: string }) {
  if (!row.actual) return <td className={styles.num}>—</td>
  const gap = row.actual.variance.profit
  return (
    <td className={styles.num} data-sign={gap > 0 ? 'up' : gap < 0 ? 'down' : 'even'} title={`Actual profit ${money(row.actual.profit, currency)}; plan ${money(row.profit, currency)}`}>
      {money(row.actual.profit, currency, { whole: true })} <em>({money(gap, currency, { sign: true, whole: true })}){row.actual.in_progress ? ' so far' : ''}</em>
    </td>
  )
}
function Row({ row, currency }: { row: LadderRow; currency: string }) {
  return (
    <tr data-state={row.state} aria-current={row.state === 'current' ? 'step' : undefined} title={row.notes || undefined}>
      <th scope="row">S{row.week}</th>
      <td className={styles.num}>{whole(row.start, currency)}</td>
      <td className={styles.num} title={`Held back: ${row.held_pct}`}>{whole(row.held_amt, currency)}</td>
      <td className={styles.num} data-col="from">{whole(row.trade_start, currency)}</td>
      <Target label="T1" value={row.t1} mark={row.milestones[0]} currency={currency} />
      <Target label="T2" value={row.t2} mark={row.milestones[1]} currency={currency} />
      <Target label="T3" value={row.t3} mark={row.milestones[2]} currency={currency} />
      <td className={styles.num} data-col="profit">{whole(row.profit, currency)}</td>
      <td className={styles.num}>{whole(row.withdraw, currency)}</td>
      <td className={styles.num} data-col="cum">{whole(row.cum_withdraw, currency)}</td>
      <td className={styles.num} data-col="total">{whole(row.total, currency)}</td>
      <Actual row={row} currency={currency} />
      <td data-col="phase">{row.phase}</td>
    </tr>
  )
}
/** The plan exactly as it states it, stage by stage, with what actually happened beside it for every stage reached. */
export function GrowthPlanTable({ ladder, currency }: { ladder: readonly LadderRow[]; currency: string }) {
  return (
    <Panel title="Wealth growth plan" headerRight={`${String(ladder.length)} stages`} bodyClassName={styles.body}>
      <div className={styles.scroll} tabIndex={0} role="region" aria-label="Wealth growth plan table">
        <table className={styles.table}>
          <thead>
            <tr><th>Stage</th><th>Start</th><th>Held</th><th>Trade start</th><th>T1</th><th>T2</th><th>T3</th><th>Profit</th><th>Withdraw</th><th>Cum W/D</th><th>Total</th><th>Actual (vs plan)</th><th>Phase</th></tr>
          </thead>
          <tbody>{ladder.map((row) => <Row key={row.week} row={row} currency={currency} />)}</tbody>
        </table>
      </div>
    </Panel>
  )
}
