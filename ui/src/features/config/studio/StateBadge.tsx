import type { DefinitionRow } from '@/data/studio'
import styles from './Studio.module.css'
const WORDS: Readonly<Record<DefinitionRow['state'], string>> = { DRAFT: 'Draft', ACTIVE: 'Active', PAUSED: 'Paused', RETIRING: 'Retiring', ARCHIVED: 'Archived', PURGED: 'Removed' }
const HINT: Readonly<Record<DefinitionRow['state'], string>> = {
  DRAFT: 'Being written. It runs nothing until it is checked, previewed and applied.', ACTIVE: 'Running now.', PAUSED: 'Switched off. It keeps its settings and can be resumed.',
  RETIRING: 'Stopped for new trades, still managing the trades it has open.', ARCHIVED: 'Deleted. Its history stays and it can be restored as a new draft.', PURGED: 'Removed for good.',
}
/** The lifecycle state in words, never by colour alone. */
export function StateBadge({ state }: { state: DefinitionRow['state'] }) {
  return <span className={styles.badge} data-state={state} title={HINT[state]}>{WORDS[state]}</span>
}
