// The conditions of a draft as the owner changes them: each change gives a new tree, and every
// condition is made from its row of the catalogue. Whether the tree may run is the engine's word.
import type { CatalogueRule, Condition, ConditionGroup, ConditionNode } from '@/contract/types'
/** The place of a member: its index in each group from the top one down. */
export type Path = readonly number[]
export type Value = number | string
export const isGroup = (node: ConditionNode): node is ConditionGroup => 'group' in node
export const EMPTY: ConditionGroup = { group: 'ALL', members: [] }
/** The tree with the node at `path` replaced by what `change` gives, or taken out where it gives null. */
function changed(root: ConditionGroup, path: Path, change: (node: ConditionNode) => ConditionNode | null): ConditionGroup {
  const [first, ...rest] = path
  if (first === undefined) {
    const next = change(root)
    return next !== null && isGroup(next) ? next : root
  }
  const members = root.members.flatMap((member, place) => {
    if (place !== first) return [member]
    if (rest.length > 0) return isGroup(member) ? [changed(member, rest, change)] : [member]
    const next = change(member)
    return next === null ? [] : [next]
  })
  return { ...root, members }
}
/** A member put at the end of the group at `path`. */
export const added = (root: ConditionGroup, path: Path, member: ConditionNode): ConditionGroup =>
  changed(root, path, (node) => (isGroup(node) ? { ...node, members: [...node.members, member] } : node))
export const removed = (root: ConditionGroup, path: Path): ConditionGroup => changed(root, path, () => null)
export const withJoin = (root: ConditionGroup, path: Path, join: ConditionGroup['group']): ConditionGroup =>
  changed(root, path, (node) => (isGroup(node) ? { ...node, group: join } : node))
/** One value of the condition at `path`. */
export const withValue = (root: ConditionGroup, path: Path, key: string, value: Value): ConditionGroup =>
  changed(root, path, (node) => (isGroup(node) ? node : { ...node, [key]: value }))
/** What the condition at `path` looks at, on which time frame. */
export const withPlace = (root: ConditionGroup, path: Path, lookAt: string, frame: Condition['time_frame']): ConditionGroup =>
  changed(root, path, (node) => (isGroup(node) ? node : { ...node, look_at: lookAt, time_frame: frame }))
/** The time frames the catalogue lets the rule use on what it looks at. */
export const framesOf = (rule: CatalogueRule, lookAt: string): readonly Condition['time_frame'][] =>
  rule.inputs.find((input) => input.look_at === lookAt)?.time_frames ?? []
/**
 * A new condition of the rule with the default of each value. It looks at `lookAt` where the rule
 * may, else at the first thing it may look at, on the first time frame offered there.
 */
export function fresh(rule: CatalogueRule, lookAt: string | null): Condition | null {
  const input = rule.inputs.find((one) => one.look_at === lookAt) ?? rule.inputs[0]
  const frame = input?.time_frames[0]
  if (input === undefined || frame === undefined) return null
  const values = rule.params.map((param): [string, Value] => {
    const type = param.value_type
    return [param.name, 'int' in type ? type.int.default : 'decimal' in type ? type.decimal.default : type.choice.default]
  })
  return { ...Object.fromEntries(values), type: rule.type, look_at: input.look_at, time_frame: frame }
}
