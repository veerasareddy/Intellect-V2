import { useCallback, useState } from 'react'
import type { DefinitionBody, DefinitionRow, StudioCatalogue } from '@/contract/types'
import type { Studio } from '../list/logic/store'
import { useRead } from '../list/useRead'
import { unfit } from './logic/sentence'
import { EMPTY } from './logic/tree'
import { ScannerForm } from './ScannerForm'
import { Steps } from './Steps'
import { StrategyForm } from './StrategyForm'
import styles from './Edit.module.css'
/** The values of a body that the catalogue does not allow, in its conditions and its gates. */
function unfitIn(body: DefinitionBody, catalogue: StudioCatalogue): number {
  const trees = body.kind === 'SCANNER' ? [body.condition] : [body.only_if?.call?.condition, body.only_if?.put?.condition, body.confirm?.condition]
  return trees.reduce((sum, tree) => sum + unfit(tree ?? EMPTY, catalogue.rules), 0)
}
interface FormProps {
  readonly body: DefinitionBody
  readonly catalogue: StudioCatalogue
  readonly scanners: readonly DefinitionRow[]
  readonly disabled: boolean
  readonly onChange: (body: DefinitionBody) => void
}
function Form({ body, catalogue, scanners, disabled, onChange }: FormProps) {
  return body.kind === 'SCANNER'
    ? <ScannerForm body={body} rules={catalogue.rules} disabled={disabled} onChange={(next) => { onChange({ ...next, kind: 'SCANNER' }) }} />
    : <StrategyForm body={body} catalogue={catalogue} scanners={scanners} disabled={disabled} onChange={(next) => { onChange({ ...next, kind: 'STRATEGY' }) }} />
}
interface Props {
  readonly studio: Studio
  readonly row: DefinitionRow
  readonly rows: readonly DefinitionRow[]
  readonly disabled: boolean
}
/** The builder of one definition, made from the engine's catalogue, on the draft as the engine holds it. */
export function Editor({ studio, row, rows, disabled }: Props) {
  const catalogue = useRead(useCallback(() => studio.engine.catalogue(), [studio]))
  const detail = useRead(useCallback(() => studio.engine.detail(row.id), [studio, row.id]))
  const [draft, setDraft] = useState<DefinitionBody | null>(null)
  const [dirty, setDirty] = useState(false)
  if (catalogue === null || detail === null) return <p className={styles.hint} role="status">Reading the catalogue and the draft…</p>
  if ('why' in catalogue) return <p className={styles.bad} role="alert">The rule catalogue could not be read. {catalogue.why}</p>
  if ('why' in detail) return <p className={styles.bad} role="alert">The draft could not be read. {detail.why}</p>
  const body = draft ?? detail.data.body
  if (body === null) return <p className={styles.bad} role="alert">This version of the app cannot read this definition, so it cannot be edited here.</p>
  const change = (next: DefinitionBody): void => { setDraft(next); setDirty(true) }
  return (
    <section className={styles.editor} aria-label="Builder">
      <p className={styles.hint}>Every condition comes from the rule catalogue, version {catalogue.data.version}. Your changes stay on this page until you save them.</p>
      <Form body={body} catalogue={catalogue.data} scanners={rows.filter((one) => one.kind === 'SCANNER')} disabled={disabled} onChange={change} />
      <Steps studio={studio} row={row} body={body} dirty={dirty} unfit={unfitIn(body, catalogue.data)} disabled={disabled} onSaved={() => { setDirty(false) }} />
    </section>
  )
}
