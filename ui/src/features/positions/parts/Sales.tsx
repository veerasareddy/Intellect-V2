import type { UnassignedSale } from '@/contract/types'
import { etClock } from '@/shared/etTime'
import { useCommandLock } from '@/shared/locks'
import { contractName, price } from '@/shared/positions/words'
import styles from './Sales.module.css'

interface SalesProps {
  readonly sales: readonly UnassignedSale[]
  readonly pending: (sale: string) => boolean
  readonly onAssign: (sale: string, trade: string) => void
}

function Row({ s, pending, onAssign }: { s: UnassignedSale } & Omit<SalesProps, 'sales'>) {
  const lock = useCommandLock()
  return (
    <li className={styles.row}>
      <span>{s.side === 'SELL' ? 'Sold' : 'Bought'} {s.qty} {contractName(s)} at {price(s.px)}, {etClock(s.at)}, account {s.account}</span>
      <span className={styles.buttons}>
        {s.side === 'BUY' ? <em>A purchase belongs to no trade, so it cannot be counted in one.</em> : null}
        {s.side === 'SELL' && s.trades.length === 0 ? <em>No open trade holds this contract.</em> : null}
        {s.trades.map((trade) => (
          <button key={trade} type="button" {...lock(pending(s.exec_key))} onClick={() => { onAssign(s.exec_key, trade) }}>Count in #{trade}</button>
        ))}
      </span>
    </li>
  )
}

/** Executions at the broker that no trade owns (13 §1): until a sale is named, an exit can wait for it. */
export function Sales({ sales, ...rest }: SalesProps) {
  if (sales.length === 0) return null
  return (
    <section className={styles.panel} aria-label="Sales not counted in any trade">
      <h2 className={styles.title}>Sales at the broker that are in none of your trades</h2>
      <ul className={styles.list}>{sales.map((s) => <Row key={s.exec_key} s={s} {...rest} />)}</ul>
    </section>
  )
}
