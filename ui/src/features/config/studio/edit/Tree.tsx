import { useState } from 'react'
import type { CatalogueRule, Condition, ConditionGroup } from '@/contract/types'
import { AddCondition } from './AddCondition'
import { pieces } from './logic/sentence'
import { added, EMPTY, framesOf, fresh, isGroup, removed, withJoin, withPlace, withValue, type Path } from './logic/tree'
import { ParamInput } from './ParamInput'
import styles from './Edit.module.css'
const JOINS: readonly { readonly join: ConditionGroup['group']; readonly label: string }[] = [
  { join: 'ALL', label: 'All of these' }, { join: 'ANY', label: 'Any one of these' }, { join: 'NOT', label: 'None of these' },
]
interface Shared {
  readonly root: ConditionGroup
  readonly rules: readonly CatalogueRule[]
  /** What a new condition looks at first. */
  readonly lookAt: string | null
  readonly disabled: boolean
  readonly onChange: (root: ConditionGroup) => void
}
const placeText = (lookAt: string): string => (lookAt === 'OPTION_STRIKE' ? 'the option strike' : lookAt)
function Place({ rule, condition, path, shared }: { readonly rule: CatalogueRule; readonly condition: Condition; readonly path: Path; readonly shared: Shared }) {
  const { root, disabled, onChange } = shared
  const frames = framesOf(rule, condition.look_at)
  const move = (lookAt: string): void => { onChange(withPlace(root, path, lookAt, framesOf(rule, lookAt).includes(condition.time_frame) ? condition.time_frame : (framesOf(rule, lookAt)[0] ?? condition.time_frame))) }
  return (
    <span className={styles.place}>
      <select className={styles.choice} aria-label="Looks at" disabled={disabled} value={condition.look_at} onChange={(e) => { move(e.target.value) }}>
        {rule.inputs.map((input) => <option key={input.look_at} value={input.look_at}>{placeText(input.look_at)}</option>)}
      </select>
      <select className={styles.choice} aria-label="Time frame" disabled={disabled} value={condition.time_frame} onChange={(e) => { const frame = frames.find((one) => one === e.target.value); if (frame !== undefined) onChange(withPlace(root, path, condition.look_at, frame)) }}>
        {frames.map((frame) => <option key={frame} value={frame}>{frame}</option>)}
      </select>
    </span>
  )
}
function ConditionBox({ condition, path, shared }: { readonly condition: Condition; readonly path: Path; readonly shared: Shared }) {
  const [open, setOpen] = useState(false)
  const rule = shared.rules.find((one) => one.type === condition.type)
  const { root, disabled, onChange } = shared
  return (
    <li className={styles.condition} aria-label={rule?.label ?? condition.type}>
      <div className={styles.sentence}>
        {rule === undefined ? <span className={styles.bad} role="alert">Intellect does not know the condition “{condition.type}”. Remove it.</span> : (
          <>
            <Place rule={rule} condition={condition} path={path} shared={shared} />
            {pieces(rule).map((piece, i) => (piece.kind === 'text' ? <span key={i}>{piece.text}</span>
              : <ParamInput key={piece.param.name} param={piece.param} value={condition[piece.param.name]} disabled={disabled} onChange={(value) => { onChange(withValue(root, path, piece.param.name, value)) }} />))}
          </>
        )}
        <span className={styles.tools}>
          {rule === undefined ? null : <button type="button" aria-expanded={open} onClick={() => { setOpen(!open) }}>What this means</button>}
          <button type="button" disabled={disabled} onClick={() => { onChange(removed(root, path)) }}>Remove</button>
        </span>
      </div>
      {open && rule !== undefined ? <p className={styles.meaning}>{rule.semantics} With the longest lengths it needs {rule.warmup_bars} completed bars.</p> : null}
    </li>
  )
}
function GroupBox({ group, path, shared }: { readonly group: ConditionGroup; readonly path: Path; readonly shared: Shared }) {
  const { root, rules, lookAt, disabled, onChange } = shared
  const add = (rule: CatalogueRule): void => { const made = fresh(rule, lookAt); if (made !== null) onChange(added(root, path, made)) }
  return (
    <div className={styles.group} data-top={path.length === 0}>
      <div role="group" aria-label="Fires when" className={styles.joins}>
        {JOINS.map(({ join, label }) => <button key={join} type="button" aria-pressed={group.group === join} disabled={disabled} onClick={() => { onChange(withJoin(root, path, join)) }}>{label}</button>)}
        {path.length === 0 ? null : <button type="button" className={styles.quietButton} disabled={disabled} onClick={() => { onChange(removed(root, path)) }}>Remove this group</button>}
      </div>
      {group.members.length === 0 ? <p className={styles.hint}>No condition yet. A group without one is refused when it is checked.</p> : null}
      <ul className={styles.members}>
        {group.members.map((member, i) => (isGroup(member)
          ? <li key={i} className={styles.inner}><GroupBox group={member} path={[...path, i]} shared={shared} /></li>
          : <ConditionBox key={i} condition={member} path={[...path, i]} shared={shared} />))}
      </ul>
      <div className={styles.adds}>
        <AddCondition rules={rules} disabled={disabled} onAdd={add} />
        <button type="button" className={styles.quietButton} disabled={disabled} onClick={() => { onChange(added(root, path, EMPTY)) }}>+ Add a group</button>
      </div>
    </div>
  )
}
interface Props extends Omit<Shared, 'root'> { readonly tree: ConditionGroup }
/** The conditions of a scanner or a gate, each made from its row of the catalogue. */
export function Tree({ tree, ...rest }: Props) {
  return <GroupBox group={tree} path={[]} shared={{ ...rest, root: tree }} />
}
