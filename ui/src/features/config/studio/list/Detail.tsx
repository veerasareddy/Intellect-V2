import { useEffect, useRef, useState, type KeyboardEvent, type RefObject, type SyntheticEvent } from 'react'
import type { DefinitionRow } from '@/contract/types'
import { useCommandLock } from '@/shared/locks'
import { Build } from '../edit/Build'
import styles from '../Studio.module.css'
import { ArchiveDialog } from './ArchiveDialog'
import { History } from './History'
import { archive, duplicate, rename, toggle } from './logic/actions'
import type { Studio, StudioState } from './logic/store'
import { KIND_WORDS, plainName, standing } from './logic/view'
import { Name, State } from './Name'
import { RestoreDialog } from './RestoreDialog'
import { ResultLine } from './ResultLine'
import { useAlive } from './useAlive'
import { useFocusBack } from './useFocusBack'

interface Common { readonly studio: Studio; readonly row: DefinitionRow; readonly disabled: boolean }

function Rename({ studio, row, disabled }: Common) {
  const [name, setName] = useState(row.name)
  const lock = useCommandLock()
  const save = (e: SyntheticEvent): void => { e.preventDefault(); void rename(studio, row.id, name) }
  return <form className={styles.rename} onSubmit={save}><input aria-label="Name" value={name} maxLength={60} onChange={(e) => { setName(e.target.value) }} /><button type="submit" className={styles.quiet} {...lock(disabled || name.trim() === row.name, name.trim() === row.name ? 'Type another name first.' : undefined)}>Rename</button></form>
}

/** Escape closes the menu and leaves the focus on what opened it. */
function closeOnEscape(e: KeyboardEvent<HTMLDetailsElement>): void {
  if (e.key !== 'Escape' || !e.currentTarget.open) return
  e.stopPropagation()
  e.currentTarget.open = false
  e.currentTarget.querySelector('summary')?.focus()
}

interface ActionsProps extends Common {
  readonly onSelect: (id: string) => void
  readonly heading: RefObject<HTMLHeadingElement | null>
}

/** What can be asked of the definition: an archived one can only be restored. */
function Actions({ studio, row, disabled, onSelect, heading }: ActionsProps) {
  const [asking, setAsking] = useState<'archive' | 'restore' | null>(null)
  const remember = useFocusBack(asking !== null, heading)
  const alive = useAlive()
  const ask = (what: 'archive' | 'restore'): void => { remember(); setAsking(what) }
  const close = (): void => { setAsking(null) }
  const copy = (): void => { void duplicate(studio, row.id).then(({ id }) => { if (id !== null && alive.current) onSelect(id) }) }
  const lock = useCommandLock()
  const { disabled: off, title } = lock(disabled)
  return (
    <div className={styles.actions}>
      {row.state === 'ACTIVE' || row.state === 'PAUSED' ? (
        // One button that stays and only says it is off, so that the focus stays on it.
        <button type="button" className={styles.primary} aria-disabled={off || undefined} title={title} onClick={() => { if (!off) void toggle(studio, row) }}>{row.state === 'ACTIVE' ? 'Pause' : 'Resume'}</button>
      ) : null}
      {row.state === 'ARCHIVED' ? <button type="button" className={styles.primary} {...lock(disabled)} onClick={() => { ask('restore') }}>Restore…</button> : (
        <details className={styles.menu} onKeyDown={closeOnEscape}>
          <summary>More</summary>
          <div className={styles.menuBody}>
            <Rename key={row.name} studio={studio} row={row} disabled={disabled} />
            <button type="button" className={styles.quiet} {...lock(disabled)} onClick={copy}>Duplicate</button>
            <button type="button" className={styles.quiet} {...lock(disabled)}onClick={() => { ask('archive') }}>Archive…</button>
          </div>
        </details>
      )}
      {asking === 'archive' ? <ArchiveDialog studio={studio} row={row} disabled={disabled} onCancel={close} onConfirm={() => { close(); void archive(studio, row.id) }} /> : null}
      {asking === 'restore' ? <RestoreDialog studio={studio} row={row} disabled={disabled} onClose={close} /> : null}
    </div>
  )
}

interface Props extends Common {
  readonly state: StudioState
  /** Every row, for the scanners that a strategy can listen to. */
  readonly rows: readonly DefinitionRow[]
  readonly onSelect: (id: string) => void
  readonly onBack: () => void
}

/** One definition across the whole width: what it does, what can be asked of it, its history. */
export function Detail({ studio, row, state, rows, disabled, onSelect, onBack }: Props) {
  const line = standing(row)
  const heading = useRef<HTMLHeadingElement>(null)
  useEffect(() => { studio.refresh() }, [studio, row.id])
  // What opened the detail is gone, and so is a button that a new state has no place for.
  useEffect(() => { if (document.activeElement === document.body) heading.current?.focus() }, [row.state])
  return (
    <article className={styles.detail} aria-label={plainName(row.name)}>
      <header className={styles.detailHead}>
        <button type="button" className={styles.back} onClick={onBack}>← All {row.kind === 'STRATEGY' ? 'strategies' : 'scanners'}</button>
        <div className={styles.titles}><h3 ref={heading} tabIndex={-1}><Name name={row.name} /></h3><State state={row.state} /><span className={styles.id}>{KIND_WORDS[row.kind]} · id {row.id}</span></div>
        <Actions studio={studio} row={row} disabled={disabled} onSelect={onSelect} heading={heading} />
        <ResultLine result={state.results.get(row.id)} waiting={state.busy.has(row.id)} onClose={() => { studio.dismiss(row.id) }} />
      </header>
      <p className={styles.bigSentence}>{row.sentence}</p>
      {line === '' ? null : <p className={styles.note}>{line}</p>}
      {row.live_approved === false ? <p className={styles.note}>Runs with simulated orders only. Live use needs your approval of this version.</p> : null}
      {row.problem === null ? null : <p className={styles.problem} role="alert">{row.problem.message}</p>}
      {row.state === 'ARCHIVED' ? null : <Build studio={studio} row={row} rows={rows} disabled={disabled} />}
      <History studio={studio} row={row} />
    </article>
  )
}
