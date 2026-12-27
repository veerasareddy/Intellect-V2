import type { DecisionDetail } from '@/contract/types'
import { useCssVar } from '@/shared/useCssVar'
import { formatDelta } from '../logic/delta'
import { STAGES } from '../logic/names'
import { took } from '../logic/values'
import { barWidths } from '../logic/waterfall'
import styles from './Waterfall.module.css'

function Bar({ width }: { readonly width: number }) {
  const ref = useCssVar<HTMLDivElement>('--w', `${String(width)}%`)
  return <div ref={ref} className={styles.bar} />
}

interface Props { readonly trace: DecisionDetail['trace']; readonly signalToFillMs: number | null }

/** Where the time of the entry went, stage by stage as the engine traced it. Bars are on a log scale; the figure beside each is the real duration. */
export function Waterfall({ trace, signalToFillMs }: Props) {
  const stages = trace.flatMap((s) => (s.took_us === null ? [] : [{ stage: s.stage, us: s.took_us }]))
  const widths = barWidths(stages.map((s) => s.us / 1000))
  return (
    <div>
      <div className={styles.head}>
        <div><div className={styles.cap}>Signal to first fill</div><div className={styles.big}>{signalToFillMs === null ? '—' : formatDelta(signalToFillMs).replace(/^\+/, '')}</div></div>
      </div>
      {stages.length === 0 ? <p className={styles.none}>No timed stages were recorded.</p> : (
        <ul className={styles.list} aria-label="Latency by stage">
          {stages.map((s, i) => (
            <li key={s.stage} className={styles.row}><span className={styles.label}>{STAGES[s.stage]}</span><span className={styles.track}><Bar width={widths[i] ?? 0} /></span><span className={styles.ms}>{took(s.us)}</span></li>
          ))}
        </ul>
      )}
      <p className={styles.scale}>Bars use a log scale so a microsecond stage and a minute-long one can share a chart.</p>
    </div>
  )
}
