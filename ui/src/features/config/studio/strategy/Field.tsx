import { useState } from 'react'
import styles from './Strategy.module.css'
interface Props {
  readonly label: string
  readonly value: number
  readonly onChange: (next: number) => void
  readonly min: number
  readonly max: number
  readonly step?: number
  /** `percent` shows a fraction as a percentage: 0.25 is typed and shown as 25. */
  readonly percent?: boolean
  readonly unit?: string
}
const shown = (v: number, percent: boolean): string => String(percent ? Math.round(v * 100 * 1e6) / 1e6 : v)
/** A number the owner types. It holds only a real number: while the box is empty or half typed, the setting keeps its last good value, and the box shows it again when left. */
export function NumberField({ label, value, onChange, min, max, step = 1, percent = false, unit }: Props) {
  const [typing, setTyping] = useState<string | null>(null)
  const edit = (text: string): void => {
    setTyping(text)
    const n = Number(text)
    if (text.trim() !== '' && Number.isFinite(n)) onChange(percent ? Number((n / 100).toFixed(6)) : n)
  }
  return (
    <label className={styles.field}>
      <span>{label}</span>
      <span className={styles.input}>
        <input type="number" inputMode="decimal" aria-label={label} value={typing ?? shown(value, percent)} min={percent ? min * 100 : min} max={percent ? max * 100 : max} step={step} onChange={(e) => { edit(e.target.value) }} onBlur={() => { setTyping(null) }} />
        {unit === undefined ? null : <small>{unit}</small>}
      </span>
    </label>
  )
}
/** Choose one of a few, shown side by side with the chosen one lit. */
export function Choice<T extends string>({ label, value, options, onChange }: { readonly label: string; readonly value: T | undefined; readonly options: readonly { readonly value: T; readonly label: string; readonly off?: string }[]; readonly onChange: (next: T) => void }) {
  return (
    <span role="group" aria-label={label} className={styles.seg}>
      {options.map((o) => <button key={o.value} type="button" aria-pressed={value === o.value} disabled={o.off !== undefined} title={o.off} onClick={() => { onChange(o.value) }}>{o.label}</button>)}
    </span>
  )
}
/** What the engine found wrong in one section, in its own words, beside the fields it is about. */
export function Problems({ issues }: { readonly issues: readonly { readonly code: string; readonly message: string }[] }) {
  return <>{issues.map((i) => <p key={`${i.code}:${i.message}`} className={styles.issue} role="alert">{i.message}</p>)}</>
}
