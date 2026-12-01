import type { Catalogue, CatalogueRule, Check, ScannerGroup } from '@/data/studio'
import { ConditionCard } from './ConditionCard'
import { isGroup, type Path } from './logic/tree'
import styles from './Builder.module.css'
const OPS: readonly { op: ScannerGroup['op']; label: string }[] = [{ op: 'ALL', label: 'All of these' }, { op: 'ANY', label: 'Any one of these' }, { op: 'NOT', label: 'None of these' }]
export interface Actions {
  readonly rules: ReadonlyMap<string, CatalogueRule>
  readonly catalogue: Catalogue
  readonly issues: Check['issues']
  readonly canNest: (depth: number) => boolean
  readonly onWhere: (path: Path, on: string, frame: string) => void
  readonly onParam: (path: Path, key: string, value: number | string | boolean) => void
  readonly onOp: (path: Path, op: ScannerGroup['op']) => void
  readonly onMove: (path: Path, delta: -1 | 1) => void
  readonly onCopy: (path: Path) => void
  readonly onRemove: (path: Path) => void
  readonly onAdd: (path: Path) => void
  readonly onAddGroup: (path: Path) => void
}
interface Props { readonly group: ScannerGroup; readonly path: Path; readonly depth: number; readonly actions: Actions }
/** A group of conditions: all, any one, or none of them must be true. It holds conditions and further groups, and says what is wrong with itself. */
export function GroupView({ group, path, depth, actions }: Props) {
  const mine = actions.issues.filter((i) => i.path.length === path.length && i.path.every((p, k) => p === path[k]) && path.length > 0)
  return (
    <div className={styles.group} data-root={path.length === 0} data-op={group.op}>
      <header className={styles.groupHead}>
        <span role="group" aria-label="When" className={styles.ops}>{OPS.map((o) => <button key={o.op} type="button" aria-pressed={group.op === o.op} onClick={() => { actions.onOp(path, o.op) }}>{o.label}</button>)}</span>
        {path.length === 0 ? null : <button type="button" className={styles.remove} aria-label="Remove this group" onClick={() => { actions.onRemove(path) }}>Remove group</button>}
      </header>
      {mine.map((i) => <p key={i.code} className={styles.issue} role="alert">{i.message}</p>)}
      <ul className={styles.items}>
        {group.items.map((item, i) => {
          const at = [...path, i]
          return isGroup(item)
            ? <li key={i} className={styles.nested}><GroupView group={item} path={at} depth={depth + 1} actions={actions} /></li>
            : <ConditionCard key={i} node={item} rule={actions.rules.get(item.type)} catalogue={actions.catalogue} path={at} issues={actions.issues} first={i === 0} last={i === group.items.length - 1} onWhere={actions.onWhere} onParam={actions.onParam} onMove={actions.onMove} onCopy={actions.onCopy} onRemove={actions.onRemove} />
        })}
      </ul>
      <footer className={styles.groupFoot}>
        <button type="button" className={styles.add} onClick={() => { actions.onAdd(path) }}>+ Add a condition</button>
        <button type="button" className={styles.addQuiet} disabled={!actions.canNest(depth + 1)} title={actions.canNest(depth + 1) ? undefined : 'Groups cannot be nested any deeper.'} onClick={() => { actions.onAddGroup(path) }}>+ Add a group</button>
      </footer>
    </div>
  )
}
