import type { DefinitionKind, DefinitionList } from '@/data/studio'
import { useCommandLock } from '@/shared/locks'
import { Segmented } from '@/shared/Segmented'
import styles from './Studio.module.css'
export type Tab = 'SCANNER' | 'STRATEGY'
export type Show = 'ALL' | 'RUNNING' | 'PAUSED' | 'DRAFT' | 'OTHER'
const SHOW: readonly { key: Show; label: string }[] = [{ key: 'ALL', label: 'All' }, { key: 'RUNNING', label: 'Running' }, { key: 'PAUSED', label: 'Paused' }, { key: 'DRAFT', label: 'Drafts' }, { key: 'OTHER', label: 'Retired' }]
interface Props {
  readonly tab: Tab; readonly onTab: (t: Tab) => void; readonly show: Show; readonly onShow: (s: Show) => void; readonly query: string; readonly onQuery: (q: string) => void
  readonly quota: DefinitionList['quota']; readonly onNew: (k: DefinitionKind) => void
}
/** The bar above the list: Scanners or Strategies, which to show, a search, and the button that makes a new draft. The limit in use sits quietly at the end. */
export function StudioBar({ tab, onTab, show, onShow, query, onQuery, quota, onNew }: Props) {
  const meter = tab === 'SCANNER' ? quota.scanners : quota.strategies
  const lock = useCommandLock()
  return (
    <div className={styles.bar}>
      <div role="tablist" aria-label="Kind" className={styles.tabs}>
        <button type="button" role="tab" aria-selected={tab === 'SCANNER'} onClick={() => { onTab('SCANNER') }}>Scanners <small>{quota.scanners.used}</small></button>
        <button type="button" role="tab" aria-selected={tab === 'STRATEGY'} onClick={() => { onTab('STRATEGY') }}>Strategies <small>{quota.strategies.used}</small></button>
      </div>
      <Segmented label="Show" options={SHOW} value={show} onChange={onShow} />
      <input className={styles.search} type="search" aria-label="Search scanners and strategies" placeholder="Search…" value={query} onChange={(e) => { onQuery(e.target.value) }} />
      <span className={styles.quota} aria-label="Limit in use">{meter.used} of {meter.max} {tab === 'SCANNER' ? 'scanners' : 'strategies'}</span>
      <button type="button" className={styles.primary} {...lock()} onClick={() => { onNew(tab === 'SCANNER' ? 'SCANNER' : 'STRATEGY') }}>{tab === 'SCANNER' ? '+ New scanner' : '+ New strategy'}</button>
    </div>
  )
}
