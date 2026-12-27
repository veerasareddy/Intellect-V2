import type { MarketContext as Context, MoxyState } from '@/contract/types'
import { written } from '@/shared/decimal'
import { REGIME } from '../logic/words'
import styles from './MarketContext.module.css'

function Moxy({ label, state }: { readonly label: string; readonly state: MoxyState | null }) {
  if (state === null) return <span>{label} <b>—</b></span>
  const { momentum, acceleration, zero_line: zero } = state
  return (
    <span>{label} <b data-tone={momentum === 'BULL' ? 'good' : 'bad'}>MOM{momentum === 'BULL' ? '↑' : '↓'}</b> <b data-tone={acceleration === 'UP' ? 'good' : 'bad'}>ACCEL{acceleration === 'UP' ? '↑' : '↓'}</b> <b data-tone={zero === 'ABOVE' ? 'good' : 'bad'}>ZERO{zero === 'ABOVE' ? '+' : '−'}</b></span>
  )
}

/** The market around the chosen instrument, in one line: the VIX and its regime, the day's expected move and its range, Moxy for calls and puts, and how many strikes are ready. Each figure is the engine's. */
export function MarketContext({ context }: { readonly context: Context }) {
  const { vix, expected_move: move, strikes_ready: ready, strikes_total: total } = context
  return (
    <section className={styles.strip} aria-label="Market context">
      <span className={styles.title}>Market context · {context.symbol}</span>
      <span>VIX {vix === null ? <b>—</b> : <><b>{written(vix.value)}</b> <i data-high={REGIME[vix.regime].high}>{REGIME[vix.regime].words}</i></>}</span>
      <span>Expected move {move === null ? <b>—</b> : <><b>±{written(move.amount)}</b> <small>({written(move.low)}–{written(move.high)})</small></>}</span>
      <Moxy label="Moxy calls" state={context.moxy_calls} />
      <Moxy label="puts" state={context.moxy_puts} />
      <span>Options ready <b>{ready}/{total}</b> <progress max={total === 0 ? 1 : total} value={ready} aria-label="Options ready" /></span>
    </section>
  )
}
