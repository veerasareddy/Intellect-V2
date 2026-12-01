import type { MarketContext as Context, MoxySideView } from '@/data/context'
import styles from './MarketContext.module.css'
const price = (v: number): string => v.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
function Moxy({ label, side }: { label: string; side: MoxySideView | null }) {
  if (side === null) return <span>{label} <b>—</b></span>
  return (
    <span>{label} <b data-tone={side.mom === 'BULL' ? 'good' : 'bad'}>MOM{side.mom === 'BULL' ? '↑' : '↓'}</b> <b data-tone={side.accel === 'UP' ? 'good' : 'bad'}>ACCEL{side.accel === 'UP' ? '↑' : '↓'}</b> <b data-tone={side.zero === 'ABOVE' ? 'good' : 'bad'}>ZERO{side.zero === 'ABOVE' ? '+' : '−'}</b></span>
  )
}
/** The market around the chosen instrument, in one line: the VIX and its regime, the day's expected move and its range, Moxy for calls and puts, and how many strikes are ready. Each figure is the engine's. */
export function MarketContext({ context }: { context: Context }) {
  const ready = context.options.total === 0 ? 0 : Math.round((context.options.ready / context.options.total) * 100)
  return (
    <section className={styles.strip} aria-label="Market context">
      <span className={styles.title}>Market context · {context.symbol}</span>
      <span>VIX {context.vix === null ? <b>—</b> : <><b>{context.vix.value.toFixed(2)}</b> <i data-tier={context.vix.tier}>{context.vix.label}</i></>}</span>
      <span>Expected move <b>±{price(context.move.amount)}</b> <small>({price(context.move.low)}–{price(context.move.high)})</small></span>
      {context.moxy === null ? <span>Moxy <b>—</b></span> : <><Moxy label="Moxy calls" side={context.moxy.calls} /><Moxy label="puts" side={context.moxy.puts} /></>}
      <span>Options ready <b>{context.options.ready}/{context.options.total}</b> <progress max={100} value={ready} aria-label="Options ready" /></span>
    </section>
  )
}
