import type { ReactNode } from 'react'
import { TOGGLES, type Indicators } from './indicators'
import styles from './ChartToolbar.module.css'
interface ToolbarProps { readonly frames: readonly string[]; readonly frame: string; readonly on: Indicators; readonly onFrame: (f: string) => void; readonly onToggle: (key: keyof Indicators) => void; readonly volumeNote?: string | undefined; /** Stands in the row of the time frames. */ readonly beside?: ReactNode }
/** The timeframes a chart can show and the lines that can be drawn on it. Heikin-Ashi candles are on until the owner turns them off. */
export function ChartToolbar({ frames, frame, on, onFrame, onToggle, volumeNote, beside }: ToolbarProps) {
  return (
    <div className={styles.bar}>
      <span role="group" aria-label="Timeframe" className={styles.group}>{frames.map((f) => <button key={f} type="button" aria-pressed={f === frame} onClick={() => { onFrame(f) }}>{f}</button>)}</span>
      {beside}
      <span role="group" aria-label="Indicators" className={styles.group}>
        {TOGGLES.map((t) => <button key={t.key} type="button" aria-pressed={on[t.key]} data-key={t.key} title={t.key === 'ha' ? 'Heikin-Ashi candles' : t.key === 'vwap' ? volumeNote : undefined} onClick={() => { onToggle(t.key) }}>{t.label}</button>)}
      </span>
    </div>
  )
}
