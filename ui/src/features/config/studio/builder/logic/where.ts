import type { ScannerGroup } from '@/data/studio'
import { isGroup, nodeAt, type Path } from './tree'
/** Where a problem is, in the words the owner sees: "Condition 2", or "Group 1 › Condition 1". The whole scanner when there is no path. */
export function where(root: ScannerGroup, path: Path): string {
  if (path.length === 0) return 'The scanner'
  return path.map((index, depth) => {
    const parent = nodeAt(root, path.slice(0, depth))
    const siblings = parent !== null && isGroup(parent) ? parent.items : []
    const node = siblings[index]
    const same = siblings.slice(0, index + 1).filter((s) => node !== undefined && isGroup(s) === isGroup(node)).length
    return `${node !== undefined && isGroup(node) ? 'Group' : 'Condition'} ${String(same)}`
  }).join(' › ')
}
