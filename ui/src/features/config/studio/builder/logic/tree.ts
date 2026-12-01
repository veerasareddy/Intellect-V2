import type { CatalogueRule, ScannerGroup, ScannerNode } from '@/data/studio'
// Editing the tree of a scanner's conditions. Every function returns a new tree and leaves the old one alone, so a draft can be undone and React sees a change.
// A position is the path of indexes from the root group: [] is the root, [1] its second item, [1, 0] the first item of that item when it is a group.
export type Path = readonly number[]
export const isGroup = (n: ScannerNode): n is ScannerGroup => 'op' in n
export const emptyRoot = (): ScannerGroup => ({ op: 'ALL', items: [] })
/** A new condition looking at `on` on `frame`, with every setting at the catalogue's default. */
export function newCondition(rule: CatalogueRule, on: string, frame: string): ScannerNode {
  return { type: rule.type, on, frame, params: Object.fromEntries(rule.params.map((p) => [p.key, p.default])) }
}
/** Whether any condition in the tree looks at `strike`, the option strike itself. */
export const looksAtStrike = (n: ScannerNode, strike: string): boolean => (isGroup(n) ? n.items.some((i) => looksAtStrike(i, strike)) : n.on === strike)
/** Change what a condition looks at and the time frame it reads. */
export const setWhere = (root: ScannerGroup, path: Path, on: string, frame: string): ScannerGroup => updateAt(root, path, (n) => (isGroup(n) ? n : { ...n, on, frame }))
function mapAt(node: ScannerNode, path: Path, change: (n: ScannerNode) => ScannerNode): ScannerNode {
  const [head, ...rest] = path
  if (head === undefined) return change(node)
  if (!isGroup(node)) return node
  return { ...node, items: node.items.map((child, i) => (i === head ? mapAt(child, rest, change) : child)) }
}
/** The root with the node at `path` changed. */
const updateAt = (root: ScannerGroup, path: Path, change: (n: ScannerNode) => ScannerNode): ScannerGroup => {
  const next = mapAt(root, path, change)
  return isGroup(next) ? next : root
}
export function nodeAt(root: ScannerNode, path: Path): ScannerNode | null {
  const [head, ...rest] = path
  if (head === undefined) return root
  if (!isGroup(root)) return null
  const child = root.items[head]
  return child === undefined ? null : nodeAt(child, rest)
}
/** Add `item` at the end of the group at `groupPath`. */
export const addItem = (root: ScannerGroup, groupPath: Path, item: ScannerNode): ScannerGroup => updateAt(root, groupPath, (g) => (isGroup(g) ? { ...g, items: [...g.items, item] } : g))
/** Remove the node at `path`. The root cannot be removed. */
export function removeAt(root: ScannerGroup, path: Path): ScannerGroup {
  const parent = path.slice(0, -1), index = path[path.length - 1]
  if (index === undefined) return root
  return updateAt(root, parent, (g) => (isGroup(g) ? { ...g, items: g.items.filter((_, i) => i !== index) } : g))
}
/** Move the node one place up (-1) or down (+1) inside its group, never out of it. */
export function moveItem(root: ScannerGroup, path: Path, delta: -1 | 1): ScannerGroup {
  const parent = path.slice(0, -1), index = path[path.length - 1]
  if (index === undefined) return root
  return updateAt(root, parent, (g) => {
    if (!isGroup(g)) return g
    const to = index + delta
    const moving = g.items[index], other = g.items[to]
    if (moving === undefined || other === undefined) return g
    return { ...g, items: g.items.map((item, i) => (i === index ? other : i === to ? moving : item)) }
  })
}
/** A copy of the node placed right after it. */
export function duplicateAt(root: ScannerGroup, path: Path): ScannerGroup {
  const parent = path.slice(0, -1), index = path[path.length - 1]
  const original = nodeAt(root, path)
  if (index === undefined || original === null) return root
  return updateAt(root, parent, (g) => (isGroup(g) ? { ...g, items: [...g.items.slice(0, index + 1), structuredClone(original), ...g.items.slice(index + 1)] } : g))
}
export const setParam = (root: ScannerGroup, path: Path, key: string, value: number | string | boolean): ScannerGroup => updateAt(root, path, (n) => (isGroup(n) ? n : { ...n, params: { ...n.params, [key]: value } }))
export const setOp = (root: ScannerGroup, path: Path, op: ScannerGroup['op']): ScannerGroup => updateAt(root, path, (n) => (isGroup(n) ? { ...n, op } : n))
/** How many conditions are in the tree, counting through every group. */
export const countConditions = (node: ScannerNode): number => (isGroup(node) ? node.items.reduce((n, i) => n + countConditions(i), 0) : 1)
