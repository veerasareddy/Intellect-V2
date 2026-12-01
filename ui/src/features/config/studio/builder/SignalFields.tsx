import type { Catalogue, ScannerBody } from '@/data/studio'
import styles from './Builder.module.css'
interface Props { readonly body: ScannerBody; readonly catalogue: Catalogue; readonly onChange: (next: ScannerBody) => void }
/** What the scanner signals when it fires: a call or a put on an instrument's options, and how long it waits before it may fire again. */
export function SignalFields({ body, catalogue, onChange }: Props) {
  return (
    <div className={styles.watch}>
      <div className={styles.side}><span id="buy-side">When it fires, buy</span>
        <span role="group" aria-labelledby="buy-side" className={styles.ops}>
          <button type="button" aria-pressed={body.direction === 'CALL'} onClick={() => { onChange({ ...body, direction: 'CALL' }) }}>A call</button>
          <button type="button" aria-pressed={body.direction === 'PUT'} onClick={() => { onChange({ ...body, direction: 'PUT' }) }}>A put</button>
        </span>
      </div>
      <label>On the options of
        <select value={body.trade ?? ''} onChange={(e) => { onChange({ ...body, trade: e.target.value }) }}>
          {body.trade === undefined || body.trade === '' ? <option value="">Choose…</option> : null}
          {catalogue.symbols.map((s) => <option key={s} value={s}>{s}</option>)}
        </select>
      </label>
      <label>Wait before firing again
        <span className={styles.number}><input type="number" aria-label="Cooldown in seconds" value={String(body.cooldown_seconds ?? 60)} min={10} max={3600} onChange={(e) => { onChange({ ...body, cooldown_seconds: e.target.value === '' ? 0 : Number(e.target.value) }) }} /><small>seconds</small></span>
      </label>
    </div>
  )
}
