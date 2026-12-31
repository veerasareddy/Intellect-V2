import { useState } from 'react'
import type { DefinitionBody, DefinitionRow, StudioChange, StudioPreviewed } from '@/contract/types'
import { useCommandLock } from '@/shared/locks'
import type { Studio } from '../list/logic/store'
import { apply, check, preview, save, type Checked } from './commands'
import { PreviewResult } from './PreviewResult'
import styles from './Edit.module.css'
type Applied = Extract<StudioChange, { state: 'APPLIED' }>
function CheckResult({ checked }: { readonly checked: Checked }) {
  if (!checked.ok) {
    return checked.problems.length === 0 ? null : (
      <ul className={styles.problems} role="alert" aria-label="What is wrong">{checked.problems.map((one) => <li key={one}>{one}</li>)}</ul>
    )
  }
  const { warmup_bars: warmup, slot_use: slots } = checked.change
  return (
    <div className={styles.checked} role="status">
      <p>Each scanner needs so many completed bars before it can judge: {Object.entries(warmup).map(([id, bars]) => `${id} ${String(bars)}`).join(' · ')}.</p>
      <p>{slots === null ? 'Market-data lines are not counted while no provider is connected.' : `Market-data lines: ${String(slots.current)} in use, ${String(slots.adds)} more for this, of ${String(slots.limit)}.`}</p>
    </div>
  )
}
/** Why each step cannot be taken yet, where it cannot. The engine judges each step again when it comes. */
function notYet(row: DefinitionRow, dirty: boolean, unfit: number, previewed: StudioPreviewed | null) {
  const unsaved = dirty ? 'Save your changes first.' : undefined
  const noDraft = row.draft_version === null ? 'There is no draft waiting.' : undefined
  return {
    save: !dirty ? 'Change something first.' : unfit > 0 ? 'A value is outside what the catalogue allows.' : undefined,
    check: unsaved ?? noDraft,
    preview: unsaved,
    apply: unsaved ?? noDraft ?? (previewed === null ? 'Preview this draft first.' : undefined),
  }
}
interface Props {
  readonly studio: Studio
  readonly row: DefinitionRow
  readonly body: DefinitionBody
  readonly dirty: boolean
  /** How many values the catalogue does not allow. */
  readonly unfit: number
  readonly disabled: boolean
  readonly onSaved: () => void
}
/** Save, check, preview and apply, each when the step before it is done, and what the engine said of each. */
export function Steps({ studio, row, body, dirty, unfit, disabled, onSaved }: Props) {
  const [checked, setChecked] = useState<Checked | null>(null)
  const [previewed, setPreviewed] = useState<StudioPreviewed | null>(null)
  const [applied, setApplied] = useState<Applied | null>(null)
  const lock = useCommandLock()
  const why = notYet(row, dirty, unfit, previewed)
  const step = (reason: string | undefined) => lock(disabled || reason !== undefined, reason)
  const onSave = (): void => { void save(studio, row, body).then((outcome) => { if (outcome?.ok === true) { setChecked(null); setPreviewed(null); onSaved() } }) }
  const onApply = (hash: string): void => { void apply(studio, row, hash).then(setApplied) }
  return (
    <div className={styles.steps}>
      <div className={styles.buttons}>
        <button type="button" className={styles.step} {...step(why.save)} onClick={onSave}>Save draft</button>
        <button type="button" className={styles.step} {...step(why.check)} onClick={() => { void check(studio, row).then(setChecked) }}>Check</button>
        <button type="button" className={styles.step} {...step(why.preview)} onClick={() => { void preview(studio, row).then(setPreviewed) }}>Preview</button>
        <button type="button" className={styles.apply} {...step(why.apply)} onClick={() => { if (previewed !== null) onApply(previewed.draft_hash) }}>Apply</button>
      </div>
      <p className={styles.hint}>A draft runs nothing. Apply needs a preview of the draft as it is saved, and Intellect judges it again then.</p>
      {checked === null ? null : <CheckResult checked={checked} />}
      {previewed === null ? null : <PreviewResult result={previewed} />}
      {applied === null ? null : <p className={styles.applied} role="status">Version {applied.version} is in force, with configuration version {applied.config_version}.</p>}
    </div>
  )
}
