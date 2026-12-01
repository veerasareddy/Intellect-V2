import type { DefinitionRow, StrategyBody } from '@/data/studio'
import { Choice, Problems } from './Field'
import { setDirection, toggleScanner } from './logic/strategy'
import styles from './Strategy.module.css'
interface Props { readonly body: StrategyBody; readonly onChange: (next: StrategyBody) => void; readonly scanners: readonly DefinitionRow[]; readonly issues: readonly { code: string; message: string }[] }
const DIRECTIONS = [{ value: 'CALL', label: 'Calls' }, { value: 'PUT', label: 'Puts' }, { value: 'BOTH', label: 'Calls and puts' }] as const
const OUT = new Set(['ARCHIVED', 'RETIRING', 'PURGED'])
/** Which scanners wake the strategy, and which sides it may trade when they do. */
export function TriggerSection({ body, onChange, scanners, issues }: Props) {
  const choices = scanners.filter((s) => !OUT.has(s.state) || body.scanner_ids.includes(s.id))
  const gone = body.scanner_ids.filter((id) => !scanners.some((s) => s.id === id))
  return (
    <section className={styles.card} aria-label="Trigger" data-bad={issues.length > 0}>
      <h5>Trigger</h5>
      <p className={styles.why}>It acts when a ticked scanner fires, and buys only the sides chosen here.</p>
      <Problems issues={issues} />
      <Choice label="Sides it trades" value={body.direction} options={DIRECTIONS} onChange={(d) => { onChange(setDirection(body, d)) }} />
      <ul className={styles.scanners} aria-label="Scanners to listen to">
        {choices.map((s) => (
          <li key={s.id}>
            <label data-on={body.scanner_ids.includes(s.id)}>
              <input type="checkbox" checked={body.scanner_ids.includes(s.id)} onChange={() => { onChange(toggleScanner(body, s.id)) }} />
              <span><b>{s.name}</b><small>{s.sentence} · {s.state === 'ACTIVE' ? 'running' : s.state.toLowerCase()}</small></span>
            </label>
          </li>
        ))}
        {gone.map((id) => <li key={id}><label data-on="true"><input type="checkbox" checked onChange={() => { onChange(toggleScanner(body, id)) }} /><span><b>{id}</b><small>This scanner no longer exists. Untick it.</small></span></label></li>)}
      </ul>
    </section>
  )
}
