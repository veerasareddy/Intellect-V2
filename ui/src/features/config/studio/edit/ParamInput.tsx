import { useId } from 'react'
import type { CatalogueParam } from '@/contract/types'
import { boundsText, typedValue } from './logic/sentence'
import type { Value } from './logic/tree'
import styles from './Edit.module.css'
interface Props {
  readonly param: CatalogueParam
  readonly value: Value | undefined
  readonly disabled: boolean
  /** The value the text stands for, or the text itself where it stands for none: then nothing can be saved. */
  readonly onChange: (value: Value) => void
}
/**
 * One gap of a sentence, made from its row of the catalogue: a choice of its options, or a number
 * that is said to be wrong outside its bounds.
 */
export function ParamInput({ param, value, disabled, onChange }: Props) {
  const type = param.value_type
  const hint = useId()
  if ('choice' in type) {
    return (
      <select className={styles.choice} aria-label={param.label} disabled={disabled} value={String(value ?? type.choice.default)} onChange={(e) => { onChange(e.target.value) }}>
        {type.choice.options.map((option) => <option key={option.key} value={option.key}>{option.text}</option>)}
      </select>
    )
  }
  const text = value === undefined ? '' : String(value)
  const good = typedValue(param, text) !== null
  return (
    <span className={styles.number}>
      <input inputMode={'int' in type ? 'numeric' : 'decimal'} aria-label={param.label} aria-invalid={!good} aria-describedby={good ? undefined : hint} title={boundsText(param)} disabled={disabled} value={text} onChange={(e) => { onChange(typedValue(param, e.target.value) ?? e.target.value) }} />
      {good ? null : <small id={hint} className={styles.bad} role="alert">{param.label}: {boundsText(param)}</small>}
    </span>
  )
}
