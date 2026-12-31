import { useId, useState, type ReactNode } from 'react'
import styles from './Edit.module.css'
interface ChoiceProps<T extends string> {
  readonly label: string
  readonly value: T | null
  readonly options: readonly { readonly key: T; readonly text: string }[]
  readonly disabled: boolean
  readonly onChange: (value: T) => void
}
/** One choice of a definition. Where none is made yet it says so, and nothing is chosen for the owner. */
export function Choice<T extends string>({ label, value, options, disabled, onChange }: ChoiceProps<T>) {
  return (
    <label className={styles.field}>
      {label}
      <select disabled={disabled} value={value ?? ''} onChange={(e) => { const next = options.find((one) => one.key === e.target.value); if (next !== undefined) onChange(next.key) }}>
        {value === null ? <option value="" disabled>Not chosen yet</option> : null}
        {options.map((one) => <option key={one.key} value={one.key}>{one.text}</option>)}
      </select>
    </label>
  )
}
interface WholeProps {
  readonly label: ReactNode
  readonly value: number | null
  readonly disabled: boolean
  /** Null where the field is empty or holds no whole number: the engine then names what is missing. */
  readonly onChange: (value: number | null) => void
}
/** A whole number of a definition. What is typed stays as it is; only a whole number is passed on. */
export function Whole({ label, value, disabled, onChange }: WholeProps) {
  const [typed, setTyped] = useState(value === null ? '' : String(value))
  const hint = useId()
  const good = /^\d+$/.test(typed.trim())
  return (
    <label className={styles.field}>
      {label}
      <input inputMode="numeric" aria-invalid={!good} aria-describedby={good ? undefined : hint} disabled={disabled} value={typed} onChange={(e) => { setTyped(e.target.value); onChange(/^\d+$/.test(e.target.value.trim()) ? Number(e.target.value) : null) }} />
      {good ? null : <small id={hint} className={styles.bad}>A whole number.</small>}
    </label>
  )
}
