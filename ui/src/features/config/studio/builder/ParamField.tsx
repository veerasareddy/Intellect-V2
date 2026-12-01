import type { CatalogueParam } from '@/data/studio'
import styles from './Builder.module.css'
type Value = number | string | boolean
interface Props { readonly param: CatalogueParam; readonly value: Value | undefined; readonly onChange: (v: Value) => void }
const bounds = (p: CatalogueParam): string => (p.min !== undefined && p.max !== undefined ? `${String(p.min)} to ${String(p.max)}` : '')
/** One setting inside a sentence: a choice, or a number that cannot be typed outside its bounds without being said so. */
export function ParamField({ param, value, onChange }: Props) {
  if (param.kind === 'enum') {
    return <select className={styles.choice} aria-label={param.label} value={String(value ?? param.default)} onChange={(e) => { onChange(e.target.value) }}>{param.options?.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}</select>
  }
  const text = String(value ?? param.default)
  return (
    <span className={styles.number} title={`${param.label}${bounds(param) === '' ? '' : `, ${bounds(param)}`}`}>
      <input type="number" inputMode="decimal" aria-label={param.label} value={text} min={param.min} max={param.max} step={param.kind === 'int' ? 1 : 'any'} onChange={(e) => { onChange(e.target.value === '' ? '' : Number(e.target.value)) }} />
      {param.unit === undefined || param.unit === 'bars' ? null : <small>{param.unit}</small>}
    </span>
  )
}
