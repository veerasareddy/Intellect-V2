import type { CatalogueRule, GatePreset, PresetConditions, RuleGate } from '@/contract/types'
import { Choice } from './Fields'
import { EMPTY } from './logic/tree'
import { Tree } from './Tree'
import styles from './Edit.module.css'
const PRESETS: readonly { readonly key: GatePreset; readonly text: string }[] = [
  { key: 'OFF', text: 'Off' }, { key: 'STANDARD', text: 'Standard' }, { key: 'STRICT', text: 'Strict' }, { key: 'CUSTOM', text: 'My own conditions' },
]
/** The gate with this preset: the conditions of the catalogue's preset, none, or the owner's own. */
function withPreset(gate: RuleGate | null, preset: GatePreset, presets: PresetConditions): RuleGate {
  if (preset === 'OFF') return { preset, condition: null }
  if (preset === 'STANDARD') return { preset, condition: presets.standard }
  if (preset === 'STRICT') return { preset, condition: presets.strict }
  return { preset, condition: gate?.condition ?? EMPTY }
}
interface Props {
  readonly label: string
  readonly gate: RuleGate | null
  readonly presets: PresetConditions
  readonly rules: readonly CatalogueRule[]
  readonly lookAt: string | null
  readonly disabled: boolean
  readonly onChange: (gate: RuleGate) => void
}
/** An Only-if or Confirm gate: a preset of the catalogue, or conditions of the owner's own. */
export function GateField({ label, gate, presets, rules, lookAt, disabled, onChange }: Props) {
  return (
    <div className={styles.gate}>
      <Choice label={label} value={gate?.preset ?? null} options={PRESETS} disabled={disabled} onChange={(preset) => { onChange(withPreset(gate, preset, presets)) }} />
      {gate?.preset === 'CUSTOM' ? <Tree tree={gate.condition ?? EMPTY} rules={rules} lookAt={lookAt} disabled={disabled} onChange={(condition) => { onChange({ preset: 'CUSTOM', condition }) }} /> : null}
    </div>
  )
}
