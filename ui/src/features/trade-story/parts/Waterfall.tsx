import type { DecisionDetail } from '@/contract/types'
import { useCssVar } from '@/shared/useCssVar'
import { spanText } from '../logic/delta'
import { STAGES } from '../logic/names'
import { took } from '../logic/values'
import { barWidths } from '../logic/waterfall'
import type { Span } from '../story/spans'
import styles from './Waterfall.module.css'

function Bar({ width }: { readonly width: number }) {
  const ref = useCssVar<HTMLDivElement>('--w', `${String(width)}%`)
  return <div ref={ref} className={styles.bar} />
}

interface Timed { readonly name: string; readonly ms: number; readonly text: string }

function Bars({ rows, label }: { readonly rows: readonly Timed[]; readonly label: string }) {
  const widths = barWidths(rows.map((r) => r.ms))
  if (rows.length === 0) return null
  return (
    <ul className={styles.list} aria-label={label}>
      {rows.map((r, i) => (
        <li key={r.name} className={styles.row}><span className={styles.label}>{r.name}</span><span className={styles.track}><Bar width={widths[i] ?? 0} /></span><span className={styles.ms}>{r.text}</span></li>
      ))}
    </ul>
  )
}

interface Props {
  readonly trace: DecisionDetail['trace']
  readonly signalToFillMs: number | null
  /** The time between the records of the trade, from the order to the receipt. */
  readonly spans: readonly Span[]
}

/** Where the time went: the entry stage by stage as the engine traced it, and the time between the records of the trade. Bars are on a log scale; the figure beside each is the real duration. */
export function Waterfall({ trace, signalToFillMs, spans }: Props) {
  const stages = trace.flatMap((s) => (s.took_us === null ? [] : [{ name: STAGES[s.stage], ms: s.took_us / 1000, text: took(s.took_us) }]))
  const between = spans.map((s) => ({ name: s.label, ms: s.ms, text: spanText(s.ms) }))
  return (
    <div>
      <div className={styles.head}>
        <div><div className={styles.cap}>Signal to first fill</div><div className={styles.big}>{signalToFillMs === null ? '—' : spanText(signalToFillMs)}</div></div>
      </div>
      {stages.length === 0 ? <p className={styles.none}>No timed stages were recorded.</p> : <Bars rows={stages} label="Latency by stage" />}
      {between.length === 0 ? null : <><div className={styles.cap}>Between the records</div><Bars rows={between} label="Time between the records" /></>}
      <p className={styles.scale}>Bars use a log scale so a microsecond stage and a minute-long one can share a chart.</p>
    </div>
  )
}
