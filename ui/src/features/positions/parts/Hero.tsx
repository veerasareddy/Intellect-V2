import type { PositionTotals } from '@/contract/types'
import { useCommandLock } from '@/shared/locks'
import { MetricTile } from '@/shared/MetricTile'
import { books } from '@/shared/positions/books'
import { money, toneOf } from '@/shared/positions/words'
import styles from './Hero.module.css'

interface HeroProps {
  readonly totals: Parameters<typeof books>[0]
  readonly timeLeft: { readonly text: string; readonly open: boolean }
  readonly pending: (subject: string) => boolean
  /** Why each button is off; undefined while it can be pressed. */
  readonly noPositions: string | undefined
  readonly noOrders: string | undefined
  readonly onFlattenAll: () => void
  readonly onCancelAll: () => void
}

function figuresOf(t: PositionTotals) {
  return {
    net: t.net_pnl, ifFills: t.if_targets_fill, positions: String(t.positions), orders: String(t.working_orders),
    deployed: t.cost === null ? '—' : `${money(t.cost, { whole: true })} → ${money(t.value, { whole: true })}`,
  }
}

function Tiles({ t, timeLeft, label }: { t: PositionTotals; timeLeft: HeroProps['timeLeft']; label: string | null }) {
  const f = figuresOf(t)
  return (
    <>
      <MetricTile value={money(f.net, { sign: true })} label="Net P/L" tone={toneOf(f.net)} sub={label ?? 'measured at the bid'} />
      <MetricTile value={f.positions} label="Positions" />
      <MetricTile value={f.orders} label="Working orders" tone="gold" />
      <MetricTile value={f.deployed} label="Deployed → now" />
      <MetricTile value={money(f.ifFills, { sign: true, whole: true })} label="If targets fill" tone={f.ifFills === null ? 'muted' : 'good'} />
      <MetricTile value={timeLeft.text} label="Time left" tone={timeLeft.open ? 'neutral' : 'muted'} />
    </>
  )
}

/** The page at a glance, and the two buttons that act on everything: close all positions, cancel all orders. */
export function Hero({ totals, timeLeft, pending, noPositions, noOrders, onFlattenAll, onCancelAll }: HeroProps) {
  const lock = useCommandLock()
  const shown = books(totals)
  return (
    <section className={styles.hero} aria-label="Positions at a glance">
      {shown.map((book) => <Tiles key={book.label ?? 'only'} t={book.totals} label={book.label} timeLeft={timeLeft} />)}
      <div className={styles.buttons} data-rows={shown.length}>
        <button type="button" className={styles.close} {...lock(pending('sell-all') || noPositions !== undefined, noPositions)} onClick={onFlattenAll}>Close all</button>
        <button type="button" className={styles.cancel} {...lock(pending('cancel-all') || noOrders !== undefined, noOrders)} onClick={onCancelAll}>✕ Cancel all</button>
      </div>
    </section>
  )
}
