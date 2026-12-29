import type { Settings } from '@/data/config/view'
import { Chip } from '@/shared/Chip'
import styles from '../ConfigPage.module.css'
export type Dialog = 'history' | 'import' | null
interface Props {
  readonly s: Settings
  readonly unsaved: number
  readonly query: string
  readonly onQuery: (q: string) => void
  readonly onDialog: (d: Dialog) => void
  readonly onExport: (() => void) | null
  readonly onReview: () => void
  /** Why nothing can be saved now; null where it can. */
  readonly why: string | null
}
function Status({ s, unsaved }: { s: Settings; unsaved: number }) {
  return (
    <div className={styles.chips}>
      <Chip tone="neutral">{s.version === null ? 'Version —' : `Version ${String(s.version)}`}</Chip>
      <Chip tone={s.waiting.length === 0 ? 'live' : 'warn'}>{s.waiting.length === 0 ? 'All in force' : `${String(s.waiting.length)} waiting to take effect`}</Chip>
      <Chip tone={unsaved === 0 ? 'neutral' : 'warn'}>{unsaved === 0 ? 'No unsaved edits' : `${String(unsaved)} unsaved ${unsaved === 1 ? 'edit' : 'edits'}`}</Chip>
    </div>
  )
}
/** The bar above the sections: the version, search, History, Export, Import, and the one Review & save. */
export function Toolbar({ s, unsaved, query, onQuery, onDialog, onExport, onReview, why }: Props) {
  return (
    <div className={styles.bar}>
      <Status s={s} unsaved={unsaved} />
      <input className={styles.search} type="search" placeholder="Search all settings…" aria-label="Search settings" value={query} onChange={(e) => { onQuery(e.target.value) }} />
      <button type="button" className={styles.tool} disabled={s.version === null} onClick={() => { onDialog('history') }}>History</button>
      {onExport === null ? null : <button type="button" className={styles.tool} disabled={s.version === null} onClick={onExport}>Export</button>}
      <button type="button" className={styles.tool} disabled={why !== null} title={why ?? undefined} onClick={() => { onDialog('import') }}>Import</button>
      <button type="button" className={styles.save} disabled={unsaved === 0 || why !== null} title={why ?? undefined} onClick={onReview}>Review & save{unsaved === 0 ? '' : ` (${String(unsaved)})`}</button>
    </div>
  )
}
