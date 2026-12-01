import { useMemo, useState } from 'react'
import type { Catalogue, CatalogueRule, Check, ScannerGroup } from '@/data/studio'
import { AddCondition } from './AddCondition'
import { GroupView, type Actions } from './GroupView'
import { defaultWhere } from './logic/defaults'
import { addItem, duplicateAt, moveItem, newCondition, removeAt, setOp, setParam, setWhere, type Path } from './logic/tree'
import styles from './Builder.module.css'
interface Props {
  readonly root: ScannerGroup
  readonly onChange: (next: ScannerGroup) => void
  /** The catalogue as this place may use it (`scoped`). */
  readonly catalogue: Catalogue
  readonly issues: Check['issues']
  /** The instrument a new condition looks at to begin with, when it may look at an instrument. */
  readonly trade: string
  /** Show a button for each indicator family above the tree, so an indicator is one press away. */
  readonly families?: readonly { readonly category: string; readonly label: string }[]
}
/** A tree of conditions: groups of all, any or none, built from the catalogue one condition at a time. Used by a scanner and by both gates of a strategy. */
export function ConditionTree({ root, onChange, catalogue, issues, trade, families }: Props) {
  const [adding, setAdding] = useState<{ path: Path; category: string | null } | null>(null)
  const rules = useMemo(() => new Map(catalogue.rules.map((r) => [r.type, r])), [catalogue])
  const actions: Actions = {
    rules, catalogue, issues, canNest: (depth) => depth <= catalogue.limits.max_depth,
    onWhere: (path, on, frame) => { onChange(setWhere(root, path, on, frame)) },
    onParam: (path, key, value) => { onChange(setParam(root, path, key, value)) }, onOp: (path, op) => { onChange(setOp(root, path, op)) },
    onMove: (path, delta) => { onChange(moveItem(root, path, delta)) }, onCopy: (path) => { onChange(duplicateAt(root, path)) }, onRemove: (path) => { onChange(removeAt(root, path)) },
    onAdd: (path) => { setAdding({ path, category: null }) }, onAddGroup: (path) => { onChange(addItem(root, path, { op: 'ALL', items: [] })) },
  }
  const pick = (rule: CatalogueRule): void => {
    if (adding !== null) { const at = defaultWhere(rule, catalogue, trade); onChange(addItem(root, adding.path, newCondition(rule, at.on, at.frame))) }
    setAdding(null)
  }
  return (
    <>
      {families === undefined ? null : (
        <div className={styles.families} role="group" aria-label="Add an indicator">
          <span>Add an indicator</span>
          {families.map((f) => <button key={f.category} type="button" onClick={() => { setAdding({ path: [], category: f.category }) }}>+ {f.label}</button>)}
        </div>
      )}
      <GroupView group={root} path={[]} depth={1} actions={actions} />
      {adding === null ? null : <AddCondition catalogue={catalogue} category={adding.category} onPick={pick} onClose={() => { setAdding(null) }} />}
    </>
  )
}
