import { useEffect, useRef } from 'react'
import type { DefinitionRow } from '@/contract/types'
import styles from '../Studio.module.css'
import { Switch } from '../Switch'
import type { StudioState } from './logic/store'
import { draftWaits, plainName, rowNotes } from './logic/view'
import { Name, State } from './Name'
import { ResultLine } from './ResultLine'

interface Common {
  readonly shared: ReadonlySet<string>
  readonly state: StudioState
  readonly locked: (id: string) => boolean
  /** The row that takes the focus when the list shows it, as on the way back from it. */
  readonly focusOn: string | null
  readonly onOpen: (id: string) => void
  readonly onToggle: (row: DefinitionRow) => void
  readonly onClose: (id: string) => void
}

interface Props extends Common {
  readonly label: string
  readonly rows: readonly DefinitionRow[]
  /** What stands where there is no row. */
  readonly empty: string
}

function Row({ d, shared, state, locked, focusOn, onOpen, onToggle, onClose }: { readonly d: DefinitionRow } & Common) {
  const more = rowNotes(d, shared)
  const switchable = d.state === 'ACTIVE' || d.state === 'PAUSED'
  const main = useRef<HTMLButtonElement>(null)
  useEffect(() => { if (focusOn === d.id) main.current?.focus() }, [focusOn, d.id])
  return (
    <li className={styles.item} data-state={d.state}>
      {switchable ? <Switch on={d.state === 'ACTIVE'} name={plainName(d.name)} busy={locked(d.id)} onToggle={() => { onToggle(d) }} /> : <span className={styles.noSwitch} aria-hidden="true" />}
      <button ref={main} type="button" className={styles.main} onClick={() => { onOpen(d.id) }}>
        <strong><Name name={d.name} /></strong>
        <span>{d.sentence}</span>
        {more === '' ? null : <small className={styles.note}>{more}</small>}
        {d.problem === null ? null : <small className={styles.problem}>{d.problem.message}</small>}
      </button>
      {draftWaits(d) ? <span className={styles.edited} title="A draft waits beside it. What is applied runs until the draft is applied.">Edited draft</span> : null}
      <State state={d.state} />
      <span className={styles.edit} aria-hidden="true">Edit ›</span>
      <ResultLine result={state.results.get(d.id)} waiting={state.busy.has(d.id)} onClose={() => { onClose(d.id) }} />
    </li>
  )
}

/** The scanners or the strategies, one line each: a switch, the name with what it does, its state. */
export function Rows({ label, rows, empty, ...row }: Props) {
  return (
    <ul className={styles.list} aria-label={label}>
      {rows.length === 0 ? <li className={styles.empty}>{empty}</li> : rows.map((d) => <Row key={d.id} d={d} {...row} />)}
    </ul>
  )
}
