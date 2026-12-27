import type { Statistics } from '@/contract/types'
import { amountSign, amountText } from '../logic/tradeWords'
import styles from './Summary.module.css'

function Cell({ label, value, tone }: { readonly label: string; readonly value: string; readonly tone?: 'good' | 'bad' | undefined }) {
  return <div className={styles.cell}><div className={styles.label}>{label}</div><div className={styles.value} data-tone={tone}>{value}</div></div>
}

/** The engine's totals for the completed trades of the book. */
export function Summary({ summary, winRate }: { readonly summary: NonNullable<Statistics['summary']>; readonly winRate: string }) {
  const sign = amountSign(summary.net)
  return (
    <div className={styles.strip}>
      <Cell label="Total" value={String(summary.trades)} />
      <Cell label="Wins" value={String(summary.wins)} tone="good" />
      {summary.flat ? <Cell label="Flat" value={String(summary.flat)} /> : null}
      <Cell label="Losses" value={String(summary.losses)} tone={summary.losses ? 'bad' : undefined} />
      <Cell label="Net P&L" value={amountText(summary.net)} tone={sign === 1 ? 'good' : sign === -1 ? 'bad' : undefined} />
      <Cell label="Win rate" value={winRate} />
    </div>
  )
}
