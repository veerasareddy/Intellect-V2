import { useCallback, useId } from 'react'
import type { DefinitionRow } from '@/contract/types'
import confirm from '@/shared/ConfirmDialog.module.css'
import { useCommandLock } from '@/shared/locks'
import { useModal } from '@/shared/useModal'
import styles from '../Studio.module.css'
import { blocked, impactLines } from './logic/impact'
import type { Studio } from './logic/store'
import { plainName } from './logic/view'
import { useRead } from './useRead'

interface Props {
  readonly studio: Studio
  readonly row: DefinitionRow
  readonly disabled: boolean
  readonly onConfirm: () => void
  readonly onCancel: () => void
}

/** Shows what an archive affects, then asks. What the engine then says is what counts. */
export function ArchiveDialog({ studio, row, disabled, onConfirm, onCancel }: Props) {
  const ref = useModal(true)
  const titleId = useId()
  const ask = useCallback(() => studio.engine.impact(row.id), [studio, row.id])
  const read = useRead(ask)
  const impact = read !== null && 'data' in read ? read.data : null
  const refused = impact !== null && blocked(impact)
  const lock = useCommandLock()
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onCancel() }}>
      <h2 id={titleId} className={styles.dialogTitle}>Archive {plainName(row.name)}?</h2>
      <p className={styles.note}>{refused ? 'This scanner cannot be archived yet.' : 'The definition stops at once and its history stays.'}</p>
      {read === null ? <p className={styles.note} role="status">Asking Intellect what this affects…</p> : null}
      {read !== null && 'why' in read ? <p className={styles.problem} role="alert">What this affects could not be read, so it is not offered. {read.why}</p> : null}
      {impact === null ? null : <ul className={styles.versions} aria-label="What this affects">{impactLines(impact).map((line) => <li key={line}>{line}</li>)}</ul>}
      <div className={styles.actions}>
        <button type="button" className={confirm.cancel} onClick={onCancel}>{refused ? 'Close' : 'Cancel'}</button>
        {impact === null || refused ? null : <button type="button" className={confirm.confirm} data-danger="true" {...lock(disabled)}onClick={onConfirm}>Archive</button>}
      </div>
    </dialog>
  )
}
