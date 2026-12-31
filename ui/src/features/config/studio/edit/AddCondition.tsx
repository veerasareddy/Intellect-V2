import type { CatalogueRule } from '@/contract/types'
import styles from './Edit.module.css'
interface Props {
  readonly rules: readonly CatalogueRule[]
  readonly disabled: boolean
  readonly onAdd: (rule: CatalogueRule) => void
}
/** Every rule of the catalogue under its family, as the catalogue orders them. Choosing one adds it. */
export function AddCondition({ rules, disabled, onAdd }: Props) {
  const families = [...new Set(rules.map((rule) => rule.family))]
  return (
    <select className={styles.add} aria-label="Add a condition" disabled={disabled} value="" onChange={(e) => { const rule = rules.find((one) => one.type === e.target.value); if (rule !== undefined) onAdd(rule) }}>
      <option value="" disabled>+ Add a condition…</option>
      {families.map((family) => (
        <optgroup key={family} label={family}>
          {rules.filter((rule) => rule.family === family).map((rule) => <option key={rule.type} value={rule.type}>{rule.label}</option>)}
        </optgroup>
      ))}
    </select>
  )
}
