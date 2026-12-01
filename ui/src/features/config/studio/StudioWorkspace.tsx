import { useMemo, useState } from 'react'
import { useShell } from '@/shared/shell'
import type { DefinitionKind, DefinitionList as List, DefinitionRow } from '@/data/studio'
import { DefinitionDetail } from './DefinitionDetail'
import { DefinitionList } from './DefinitionList'
import type { Result } from './lifecycle'
import { NewDefinition } from './NewDefinition'
import { StudioBar, type Show, type Tab } from './StudioBar'
import { useDefinitions } from './useDefinitions'
import { useLifecycle } from './useLifecycle'
import styles from './Studio.module.css'
const ORDER: Readonly<Record<string, number>> = { ACTIVE: 0, PAUSED: 1, DRAFT: 2 }
const inShow = (d: DefinitionRow, show: Show): boolean => (show === 'ALL' ? true : show === 'RUNNING' ? d.state === 'ACTIVE' : show === 'PAUSED' ? d.state === 'PAUSED' : show === 'DRAFT' ? d.state === 'DRAFT' : !['ACTIVE', 'PAUSED', 'DRAFT'].includes(d.state))
const matches = (d: DefinitionRow, tab: Tab, show: Show, query: string): boolean =>
  (tab === 'STRATEGY' ? d.kind === 'STRATEGY' : d.kind !== 'STRATEGY') && inShow(d, show) && `${d.name} ${d.sentence} ${d.id}`.toLowerCase().includes(query.trim().toLowerCase())
const rank = (d: DefinitionRow): number => ORDER[d.state] ?? 3
interface LoadedProps { readonly ready: List; readonly reload: () => void }
/** The studio once the list has loaded: the list with its bar, or the one opened across the whole width. */
function Loaded({ ready, reload }: LoadedProps) {
  const life = useLifecycle(reload)
  const [tab, setTab] = useState<Tab>('SCANNER')
  const [show, setShow] = useState<Show>('ALL')
  const [query, setQuery] = useState('')
  const { params } = useShell()
  const [picked, setPicked] = useState<string | null>(params.get('definition'))
  const [making, setMaking] = useState<DefinitionKind | null>(null)
  const shown = useMemo(() => ready.definitions.filter((d) => matches(d, tab, show, query)).sort((a, b) => rank(a) - rank(b)), [ready, tab, show, query])
  const open = picked === null ? null : ready.definitions.find((d) => d.id === picked) ?? null
  const showAll = (id: string): void => { setPicked(id); setShow('ALL'); setQuery('') }
  const back = (result?: Result): void => { setPicked(null); reload(); life.show(result ?? null) }
  return (
    <>
      {picked !== null && open === null ? <p className={styles.note} role="status">Opening…</p> : null}
      {open ? <DefinitionDetail key={open.id} row={open} scanners={ready.definitions.filter((d) => d.kind === 'SCANNER')} onChanged={reload} onSelect={showAll} onBack={back} /> : null}
      {picked === null ? (
        <>
          <StudioBar tab={tab} onTab={setTab} show={show} onShow={setShow} query={query} onQuery={setQuery} quota={ready.quota} onNew={setMaking} />
          {life.result ? <p className={styles.result} data-ok={life.result.ok} role={life.result.ok ? 'status' : 'alert'}>{life.result.text}</p> : null}
          <DefinitionList label={tab === 'SCANNER' ? 'Scanners' : 'Strategies'} rows={shown} busy={life.busy} onOpen={setPicked} onToggle={life.toggle} />
        </>
      ) : null}
      {making ? <NewDefinition kind={making} onClose={() => { setMaking(null) }} onMade={(id) => { setMaking(null); showAll(id); reload() }} /> : null}
    </>
  )
}
/** The Scanner and Strategy Studio: a list of what runs, one line each with a switch, and, once one is opened, its editor across the whole width. */
export function StudioWorkspace() {
  const { feed, reload } = useDefinitions()
  const ready = feed.state === 'ready' ? feed.value : null
  if (!ready) return feed.state === 'failed' ? <p className={styles.problem} role="alert">Your scanners and strategies could not be loaded. The page tries again every few seconds.</p> : <p className={styles.note} role="status">Loading your scanners and strategies…</p>
  return (
    <section className={styles.studio} aria-label="Scanner & Strategy Studio">
      <header className={styles.top}>
        <div><h2>Scanners &amp; Strategies</h2><p>Scanners watch the market and fire. Strategies decide what to do when they do.</p></div>
        <span className={styles.epoch} title="Moves forward every time something that runs is changed.">Plan epoch {ready.plan_epoch}</span>
      </header>
      <Loaded ready={ready} reload={reload} />
    </section>
  )
}
