import type { ReactNode } from 'react'
import type { Known,MoxyAggregate as Aggregate, MoxySide } from '@/contract/types'
import { etClock } from '@/shared/etTime'
import { Panel } from '@/shared/Panel'
import { leanChip, reasonsOf, valueOf } from '../logic/format'
import { MoxyChart } from './MoxyChart'
import styles from './Moxy.module.css'

const KEY: readonly { readonly mix: string; readonly says: string }[] = [
  { mix: 'CALLS ↑ + PUTS ↓', says: 'Buying pressure on the upside.' },
  { mix: 'CALLS ↓ + PUTS ↑', says: 'Buying pressure on the downside.' },
  { mix: 'BOTH ↑', says: 'Both sides bid: a larger move, direction not decided.' },
  { mix: 'BOTH ↓', says: 'Both sides sold: premium is decaying, a quiet market.' },
]
/** The rule behind the chip, shown on hover (REQ-UI-055). */
const RULE = 'Calls rising and puts falling leans up. Calls falling and puts rising leans down. Both the same way: no direction.'

/** Which line of the key describes the two momentum words; it decides no lean, the engine does. */
const caseOf = (calls: MoxySide, puts: MoxySide): number => (calls.state.momentum === 'BULL' ? (puts.state.momentum === 'BULL' ? 2 : 0) : puts.state.momentum === 'BULL' ? 1 : 3)

function Curves({ title, side }: { readonly title: string; readonly side: MoxySide }) {
  const last = side.points[side.points.length - 1]
  return (
    <>
      <MoxyChart side={side} label={`${title} Moxy, summed`} />
      <p className={styles.axis}><span>{etClock(side.points[0]?.start)}</span><span>{etClock(last?.start)}</span></p>
      <div className={styles.verdict}><p>{side.state.momentum === 'BULL' ? 'These options are gaining value: the blue line is above the yellow line.' : 'These options are losing value: the blue line is below the yellow line.'}</p></div>
    </>
  )
}

function States({ side }: { readonly side: MoxySide }) {
  const { momentum, acceleration, zero_line: zero } = side.state
  return <span className={styles.states}><b data-tone={momentum === 'BULL' ? 'good' : 'bad'}>MOM: {momentum}</b><b data-tone={acceleration === 'UP' ? 'good' : 'bad'}>ACCEL: {acceleration}</b><b data-tone={zero === 'ABOVE' ? 'good' : 'bad'}>ZERO: {zero}</b></span>
}

function Side({ title, figure, icon }: { readonly title: string; readonly figure: Known<MoxySide>; readonly icon: string }) {
  const side = valueOf(figure)
  return (
    <article className={styles.side} aria-label={title}>
      <header>
        <h3>{icon} {title} {side === null ? null : <small>{side.strikes} strikes{side.left_out > 0 ? <span title="Strikes without a complete history or without a delta are not read: a short history would bend the trend."> · {side.left_out} left out</span> : null}</small>}</h3>
        {side === null ? null : <States side={side} />}
      </header>
      {side === null ? <p className={styles.warming} role="status">— {reasonsOf([['', figure]])[0]?.reason}</p> : <Curves title={title} side={side} />}
    </article>
  )
}

/** The Moxy of every call strike and every put strike between delta 0.10 and 0.70, summed bar by bar and drawn side by side. */
export function MoxyAggregate({ moxy, mark }: { readonly moxy: Aggregate; readonly mark: ReactNode }) {
  const calls = valueOf(moxy.calls)
  const puts = valueOf(moxy.puts)
  const now = calls === null || puts === null ? null : caseOf(calls, puts)
  const lean = valueOf(moxy.lean)
  const chip = lean === null ? null : leanChip(lean)
  return (
    <Panel title="Veera Moxy aggregate" headerRight={<>{mark}<span className={`${styles.chip} ${styles.headChip}`} data-tone={chip?.tone ?? 'muted'} title={RULE}>{chip?.text ?? 'NO LEAN'}</span><span className={styles.legend}>Δ10–70 · 2-minute bars · <i data-line="mom">Momentum</i> <i data-line="signal">Signal</i></span></>} className={styles.panel}>
      <div className={styles.sides}>
        <Side title="Calls Δ10–70" figure={moxy.calls} icon="▲" />
        <Side title="Puts Δ10–70" figure={moxy.puts} icon="▼" />
      </div>
      <ul className={styles.key} aria-label="What the two sides say together">
        {KEY.map((k, i) => <li key={k.mix} data-now={i === now}><b>{k.mix}</b><span>{k.says}</span></li>)}
      </ul>
    </Panel>
  )
}
