import type { Scalar, SettingField } from '@/data/config/fields'
import styles from './Control.module.css'
interface Props { readonly f: SettingField; readonly value: Scalar; readonly invalid: boolean; readonly compact?: boolean; readonly disabled?: boolean; readonly onChange: (v: Scalar) => void }
const name = (f: SettingField): string => (f.item_label === null || f.label.includes(f.item_label) ? f.label : `${f.label} (${f.item_label})`)
/** The control for one setting: a switch, a number with its unit, a choice, a clock time, or text. */
export function Control({ f, value, invalid, compact = false, disabled = false, onChange }: Props) {
  const label = name(f)
  if (f.kind === 'toggle') {
    const on = value === true || value === 'true'
    return <button type="button" role="switch" aria-checked={on} aria-label={label} className={styles.switch} disabled={disabled} onClick={() => { onChange(!on) }}><span className={styles.knob} /><span className={styles.state}>{on ? 'On' : 'Off'}</span></button>
  }
  if (f.kind === 'select' && f.options) {
    return <select className={styles.input} data-compact={compact} aria-label={label} aria-invalid={invalid} value={String(value)} disabled={disabled} onChange={(e) => { onChange(e.target.value) }}>{f.options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}</select>
  }
  return (
    <span className={styles.wrap}>
      <input className={styles.input} data-compact={compact} aria-label={label} aria-invalid={invalid} inputMode={f.kind === 'number' ? 'decimal' : 'text'} placeholder={f.kind === 'time' ? 'HH:MM' : undefined} value={String(value)} disabled={disabled} onChange={(e) => { onChange(e.target.value) }} />
      {f.unit === '' ? null : <span className={styles.unit}>{f.unit}</span>}
    </span>
  )
}
