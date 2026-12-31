import { useMemo, useState } from 'react'
import type { DefinitionKind, DefinitionRow } from '@/contract/types'
import type { StudioEngine } from '@/data/studioEngine'
import { useCommandLock } from '@/shared/locks'
import { Segmented } from '@/shared/Segmented'
import { useShell } from '@/shared/shell'
import styles from '../Studio.module.css'
import { Detail } from './Detail'
import { toggle } from './logic/actions'
import { NEW, type Studio, type StudioState } from './logic/store'
import { plainName, sharedNames, shownRows, SHOWS, tabCount, type Show } from './logic/view'
import { NewDialog } from './NewDialog'
import { ResultLine } from './ResultLine'
import { Rows } from './Rows'
import { useFocusBack } from './useFocusBack'
import { useStudio } from './useStudio'

const PLURAL: Readonly<Record<DefinitionKind, string>> = { SCANNER: 'Scanners', STRATEGY: 'Strategies' }

interface BarProps {
  readonly rows: readonly DefinitionRow[]
  readonly kind: DefinitionKind
  readonly show: Show
  readonly query: string
  readonly disabled: boolean
  readonly onKind: (k: DefinitionKind) => void
  readonly onShow: (s: Show) => void
  readonly onQuery: (q: string) => void
  readonly onNew: () => void
}

function Bar({ rows, kind, show, query, disabled, onKind, onShow, onQuery, onNew }: BarProps) {
  const lock = useCommandLock()
  return (
    <div className={styles.bar}>
      <div role="tablist" aria-label="Kind" className={styles.tabs}>
        {(['SCANNER', 'STRATEGY'] as const).map((k) => (
          <button key={k} type="button" role="tab" aria-selected={kind === k} onClick={() => { onKind(k) }}>{PLURAL[k]} <small>{tabCount(rows, k)}</small></button>
        ))}
      </div>
      <Segmented label="Show" options={SHOWS} value={show} onChange={onShow} />
      <input className={styles.search} type="search" aria-label="Search scanners and strategies" placeholder="Search…" value={query} onChange={(e) => { onQuery(e.target.value) }} />
      <button type="button" className={styles.primary} {...lock(disabled)} onClick={onNew}>{kind === 'SCANNER' ? '+ New scanner' : '+ New strategy'}</button>
    </div>
  )
}

/** What was said about a definition whose row is not on the screen, with its name. */
function Elsewhere({ studio, state, shown }: { readonly studio: Studio; readonly state: StudioState; readonly shown: readonly DefinitionRow[] }) {
  return [...state.results].filter(([id]) => !shown.some((d) => d.id === id)).map(([id, result]) => {
    const row = state.rows?.find((d) => d.id === id)
    return <ResultLine key={id} result={result} name={row === undefined ? undefined : plainName(row.name)} onClose={() => { studio.dismiss(id) }} />
  })
}

/** What a list without a row says: the next step, or how to see the rest. */
const emptyText = (rows: readonly DefinitionRow[], kind: DefinitionKind): string => (rows.some((d) => d.kind === kind)
  ? 'Nothing matches. Clear the search or choose All.'
  : `No ${PLURAL[kind].toLowerCase()} yet. Press + New ${kind.toLowerCase()} to make your first one, blank or from a template.`)

interface LoadedProps { readonly studio: Studio; readonly state: StudioState; readonly rows: readonly DefinitionRow[]; readonly old: boolean }

/** The list with its bar, or the one definition that is open. */
function Loaded({ studio, state, rows, old }: LoadedProps) {
  const { params } = useShell()
  const [kind, setKind] = useState<DefinitionKind>('SCANNER')
  const [show, setShow] = useState<Show>('ALL')
  const [query, setQuery] = useState('')
  const [picked, setPicked] = useState<string | null>(params.get('definition'))
  const [making, setMaking] = useState<DefinitionKind | null>(null)
  const [left, setLeft] = useState<string | null>(null) // the row to come back to
  const remember = useFocusBack(making !== null)
  const shared = useMemo(() => sharedNames(rows), [rows])
  const open = rows.find((d) => d.id === picked)
  const list = shownRows(rows, kind, show, query)
  const locked = (id: string): boolean => old || state.busy.has(id)
  const pick = (id: string): void => { setLeft(null); setPicked(id) }
  const made = (id: string): void => { setMaking(null); setShow('ALL'); setQuery(''); pick(id) }
  return (
    <>
      {open !== undefined ? (
        <Detail key={open.id} studio={studio} row={open} state={state} rows={rows} disabled={locked(open.id)} onSelect={made} onBack={() => { setKind(open.kind); setLeft(open.id); setPicked(null) }} />
      ) : (
        <>
          <Bar rows={rows} kind={kind} show={show} query={query} disabled={locked(NEW)} onKind={setKind} onShow={setShow} onQuery={setQuery} onNew={() => { remember(); setMaking(kind) }} />
          <Elsewhere studio={studio} state={state} shown={list} />
          <Rows label={PLURAL[kind]} rows={list} empty={emptyText(rows, kind)} shared={shared} state={state} locked={locked} focusOn={left} onOpen={pick} onToggle={(row) => { void toggle(studio, row) }} onClose={studio.dismiss} />
        </>
      )}
      {making === null ? null : <NewDialog key={making} studio={studio} kind={making} disabled={locked(NEW)} onClose={() => { setMaking(null) }} onMade={made} onScanner={() => { setKind('SCANNER'); setMaking('SCANNER') }} />}
    </>
  )
}

/** The Studio as the engine holds it: the list, what can be asked of each, and nothing decided here. */
export function EngineStudio({ engine }: { readonly engine: StudioEngine }) {
  const { studio, state } = useStudio(engine)
  const why = state.lost ?? state.unread
  const again = <button type="button" className={styles.quiet} onClick={studio.retry}>Try again</button>
  return (
    <section className={styles.studio} aria-label="Scanner & Strategy Studio">
      <header className={styles.top}>
        <div><h2>Scanners &amp; Strategies</h2><p>Scanners watch the market and fire. Strategies decide what to do when they do.</p></div>
      </header>
      {why === null ? null : (
        <>
          <p className={styles.problem} role="alert">{state.rows === null ? `Your scanners and strategies could not be loaded. ${why}` : `This list may be old. ${why} Nothing can be changed until Intellect answers again.`}</p>
          <div className={styles.actions}>{again}</div>
        </>
      )}
      {state.rows === null ? (why === null ? <p className={styles.note} role="status">Loading your scanners and strategies…</p> : null)
        : <Loaded studio={studio} state={state} rows={state.rows} old={why !== null} />}
    </section>
  )
}
