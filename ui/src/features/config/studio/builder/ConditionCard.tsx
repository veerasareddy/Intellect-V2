import { useState } from 'react'
import type { Catalogue, CatalogueRule, Check, ScannerNode } from '@/data/studio'
import { afterOne, completedBars, pieces, warmup } from './logic/sentence'
import type { Path } from './logic/tree'
import { ParamField } from './ParamField'
import { Where } from './Where'
import styles from './Builder.module.css'
type Condition = Extract<ScannerNode, { type: string }>
interface Props {
  readonly node: Condition
  readonly rule: CatalogueRule | undefined
  readonly catalogue: Catalogue
  readonly path: Path
  readonly issues: Check['issues']
  readonly first: boolean
  readonly last: boolean
  readonly onWhere: (path: Path, on: string, frame: string) => void
  readonly onParam: (path: Path, key: string, value: number | string | boolean) => void
  readonly onMove: (path: Path, delta: -1 | 1) => void
  readonly onCopy: (path: Path) => void
  readonly onRemove: (path: Path) => void
}
type PieceOf = ReturnType<typeof pieces>[number]
const textAfter = (before: PieceOf | undefined, node: Condition, text: string): string => (before?.kind === 'param' && node.params[before.param.key] === 1 ? afterOne(text) : text)
/** One condition as a sentence with its settings inside it, what it means, how many bars it needs, and what is wrong with it when something is. */
export function ConditionCard({ node, rule, catalogue, path, issues, first, last, onWhere, onParam, onMove, onCopy, onRemove }: Props) {
  const [info, setInfo] = useState(false)
  const mine = issues.filter((i) => i.path.length === path.length && i.path.every((p, k) => p === path[k]))
  return (
    <li className={styles.condition} data-bad={mine.length > 0} aria-label={rule?.label ?? 'Unknown condition'}>
      <div className={styles.sentenceRow}>
        <p className={styles.sentenceText}>
          {rule === undefined ? <span>Unknown condition “{node.type}”</span> : <Where rule={rule} catalogue={catalogue} on={node.on} frame={node.frame} onChange={(on, frame) => { onWhere(path, on, frame) }} />}
          {rule === undefined ? null : pieces(rule).map((p, i, all) => (p.kind === 'text' ? <span key={i}>{textAfter(all[i - 1], node, p.text)}</span> : <ParamField key={p.param.key} param={p.param} value={node.params[p.param.key]} onChange={(v) => { onParam(path, p.param.key, v) }} />))}
        </p>
        <span className={styles.tools}>
 {rule === undefined ? null : <button type="button" aria-label="What this means" aria-expanded={info} onClick={() => { setInfo(!info) }}>ⓘ</button>}
          <button type="button" aria-label="Move up" disabled={first} onClick={() => { onMove(path, -1) }}>↑</button>
          <button type="button" aria-label="Move down" disabled={last} onClick={() => { onMove(path, 1) }}>↓</button>
          <button type="button" aria-label="Duplicate this condition" onClick={() => { onCopy(path) }}>⧉</button>
          <button type="button" aria-label="Remove this condition" onClick={() => { onRemove(path) }}>✕</button>
        </span>
      </div>
      {rule === undefined || !info ? null : <p className={styles.meaning}>{rule.semantics} <b>Needs {completedBars(warmup(rule, node.params))}.</b></p>}
      {mine.map((i) => <p key={`${i.code}:${i.message}`} className={styles.issue} role="alert">{i.message}</p>)}
    </li>
  )
}
