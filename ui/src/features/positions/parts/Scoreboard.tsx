import type { PositionTotals } from '@/contract/types'
import { Bar } from '@/shared/Bar'
import { written } from '@/shared/decimal'
import { Panel } from '@/shared/Panel'
import { books } from '@/shared/positions/books'
import { money } from '@/shared/positions/words'
import styles from './Scoreboard.module.css'

function Cell({ label, value, tone }: { label: string; value: string; tone: 'good' | 'bad' | 'neutral' }) {
  return <div className={styles.cell} data-tone={tone}><div className={styles.cap}>{label}</div><div className={styles.val}>{value}</div></div>
}

function Book({ t, label }: { t: PositionTotals; label: string | null }) {
  const risk = t.max_loss
  // Geometry of the bar from the engine's two counts; no figure is shown from it.
  const covered = t.contracts === 0 ? 0 : (t.covered / t.contracts) * 100
  return (
    <div>
      {label === null ? null : <div className={styles.cap}>{label}</div>}
      <div className={styles.grid}>
        <Cell label="If targets fill" value={money(t.if_targets_fill, { sign: true, whole: true })} tone="good" />
        <Cell label="Max risk" value={risk === null ? '—' : `−${money(risk, { whole: true })}`} tone="bad" />
        <Cell label="Reward : risk" value={t.reward_to_risk === null ? '—' : written(t.reward_to_risk)} tone="neutral" />
      </div>
      <div className={styles.coverage}><span>Contracts with a sell order</span><span>{`${String(t.covered)}/${String(t.contracts)}`}</span></div>
      <Bar pct={covered} tone="gold" />
    </div>
  )
}

/** What the targets would add, the most the open positions can lose, and how much of them a sell order covers. */
export function Scoreboard({ totals }: { totals: Parameters<typeof books>[0] }) {
  const shown = books(totals)
  return (
    <Panel title="Position scoreboard">
      {shown.map((b) => <Book key={b.label ?? 'only'} t={b.totals} label={b.label} />)}
    </Panel>
  )
}
