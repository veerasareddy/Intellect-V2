import type { Intel, MoxySide } from '@/data/intel'
import { Panel } from '@/shared/Panel'
import { etClock } from '@/shared/etTime'
import { leanChip } from '../logic/format'
import { MoxyChart } from './MoxyChart'
import styles from './Moxy.module.css'
const KEY: readonly { readonly mix: string; readonly says: string }[] = [
  { mix: 'CALLS ↑ + PUTS ↓', says: 'Buying pressure on the upside.' },
  { mix: 'CALLS ↓ + PUTS ↑', says: 'Buying pressure on the downside.' },
  { mix: 'BOTH ↑', says: 'Both sides bid: a larger move, direction not decided.' },
  { mix: 'BOTH ↓', says: 'Both sides sold: premium is decaying, a quiet market.' },
]
const caseOf = (calls: MoxySide, puts: MoxySide): number => (calls.mom === 'BULL' ? (puts.mom === 'BULL' ? 2 : 0) : puts.mom === 'BULL' ? 1 : 3)
function Side({ title, side, icon }: { readonly title: string; readonly side: MoxySide; readonly icon: string }) {
  const chip = leanChip(side.chip)
  const last = side.points[side.points.length - 1]
  return (
    <article className={styles.side} aria-label={title}>
      <header>
        <h3>{icon} {title} <small>{side.strikes} strikes{side.excluded > 0 ? <span title="Strikes in the band whose history is not complete are not read: a short history would bend the trend."> · {side.excluded} left out, history incomplete</span> : null}</small></h3>
        <span className={styles.states}><b data-tone={side.mom === 'BULL' ? 'good' : 'bad'}>MOM: {side.mom}</b><b data-tone={side.accel === 'UP' ? 'good' : 'bad'}>ACCEL: {side.accel}</b><b data-tone={side.zero === 'ABOVE' ? 'good' : 'bad'}>ZERO: {side.zero}</b></span>
      </header>
      <MoxyChart side={side} label={`${title} Moxy, averaged`} />
      <p className={styles.axis}><span>{etClock(side.points[0]?.t)}</span><span>{etClock(last?.t)}</span></p>
      <div className={styles.verdict}><span className={styles.chip} data-tone={chip.tone}>{chip.text}</span><p><b>{side.headline}</b><br />{side.detail}</p></div>
    </article>
  )
}
/** The Moxy of every call strike and every put strike between delta 0.10 and 0.70, averaged bar by bar and drawn side by side. */
export function MoxyAggregate({ moxy }: { readonly moxy: NonNullable<Intel['moxy']> }) {
  const now = caseOf(moxy.calls, moxy.puts)
  return (
    <Panel title="Veera Moxy aggregate" headerRight={<span className={styles.legend}>Δ10–70 · 2-minute bars · <i data-line="mom">Momentum</i> <i data-line="signal">Signal</i></span>} className={styles.panel}>
      <div className={styles.sides}>
        <Side title="Calls Δ10–70" side={moxy.calls} icon="▲" />
        <Side title="Puts Δ10–70" side={moxy.puts} icon="▼" />
      </div>
      <ul className={styles.key} aria-label="What the two sides say together">
        {KEY.map((k, i) => <li key={k.mix} data-now={i === now}><b>{k.mix}</b><span>{k.says}</span></li>)}
      </ul>
    </Panel>
  )
}
