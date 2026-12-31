import { useState } from 'react'
import type { DefinitionRow } from '@/contract/types'
import type { Studio } from '../list/logic/store'
import { Editor } from './Editor'
import styles from './Edit.module.css'
interface Props {
  readonly studio: Studio
  readonly row: DefinitionRow
  readonly rows: readonly DefinitionRow[]
  readonly disabled: boolean
}
/** The builder, opened on request: until then the page reads neither the catalogue nor the draft for it. */
export function Build({ studio, row, rows, disabled }: Props) {
  const [open, setOpen] = useState(false)
  return (
    <div className={styles.build}>
      <button type="button" className={styles.step} aria-expanded={open} onClick={() => { setOpen(!open) }}>{open ? 'Close the builder' : 'Edit the rules'}</button>
      {open ? <Editor studio={studio} row={row} rows={rows} disabled={disabled} /> : null}
    </div>
  )
}
