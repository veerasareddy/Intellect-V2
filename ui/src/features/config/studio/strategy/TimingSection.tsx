import type { StrategyBody, StrategyPart } from '@/data/studio'
import { useCssVar } from '@/shared/useCssVar'
import { NumberField, Problems } from './Field'
import { addWindow, removeWindow, setWindow, stripSpan } from './logic/strategy'
import styles from './Strategy.module.css'
interface Props { readonly body: StrategyBody; readonly onChange: (next: StrategyBody) => void; readonly part: StrategyPart; readonly issues: readonly { code: string; message: string }[] }
const HOURS = ['09', '10', '11', '12', '13', '14', '15', '16']
function Span({ from, to }: { readonly from: string; readonly to: string }) {
  const span = stripSpan({ from, to })
  const lane = useCssVar<HTMLSpanElement>('--left', `${String(span?.left ?? 0)}%`)
  const fill = useCssVar<HTMLSpanElement>('--width', `${String(span?.width ?? 0)}%`)
  return span === null ? null : <span ref={lane} className={styles.lane}><span ref={fill} className={styles.fill} /></span>
}
/** When the strategy may enter, drawn on a strip of the trading day and written as times in a named zone; how long it rests between entries; how many trades it keeps open. */
export function TimingSection({ body, onChange, part, issues }: Props) {
  return (
    <section className={styles.card} aria-label="Timing" data-bad={issues.length > 0}>
      <h5>Timing</h5>
      <p className={styles.why}>Entries are allowed only inside these windows, in the time zone chosen here.</p>
      <Problems issues={issues} />
      <div className={styles.windows}>
        {body.windows.map((w, i) => (
          <div key={i} className={styles.window} role="group" aria-label={`Window ${String(i + 1)}`}>
            <input className={styles.time} aria-label={`Window ${String(i + 1)} from`} value={w.from} maxLength={5} placeholder="09:35" onChange={(e) => { onChange(setWindow(body, i, { ...w, from: e.target.value })) }} />
            <span>to</span>
            <input className={styles.time} aria-label={`Window ${String(i + 1)} to`} value={w.to} maxLength={5} placeholder="15:30" onChange={(e) => { onChange(setWindow(body, i, { ...w, to: e.target.value })) }} />
            <button type="button" aria-label={`Remove window ${String(i + 1)}`} onClick={() => { onChange(removeWindow(body, i)) }}>Remove</button>
          </div>
        ))}
        <div className={styles.strip} role="img" aria-label="Trade windows on the day from 09:00 to 16:30">
          {body.windows.map((w, i) => <Span key={i} from={w.from} to={w.to} />)}
          <ol aria-hidden="true">{HOURS.map((h) => <li key={h}>{h}</li>)}</ol>
        </div>
        <button type="button" className={styles.add} onClick={() => { onChange(addWindow(body)) }} disabled={body.windows.length >= 6}>+ Add a window</button>
      </div>
      <div className={styles.row}>
        <label className={styles.field}><span>Time zone</span>
          <select value={body.time_zone} onChange={(e) => { onChange({ ...body, time_zone: e.target.value }) }}>{part.zones.map((z) => <option key={z.value} value={z.value}>{z.label} ({z.value})</option>)}</select>
        </label>
        <NumberField label="Rest between entries" value={body.cooldown_minutes} min={0} max={240} unit="minutes" onChange={(v) => { onChange({ ...body, cooldown_minutes: v }) }} />
        <NumberField label="Open trades at once" value={body.max_concurrent} min={1} max={10} onChange={(v) => { onChange({ ...body, max_concurrent: v }) }} />
      </div>
    </section>
  )
}
