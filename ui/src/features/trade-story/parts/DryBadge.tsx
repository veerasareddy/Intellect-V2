import type { Trade } from '@/contract/types'
import styles from './DryBadge.module.css'

/** The mark of a dry-run trade (REQ-DRY-004). */
export function DryBadge({ book }: { readonly book: Trade['book'] }) {
  return book === 'DRY' ? <span className={styles.tag} title="Dry run: not sent to a broker">🧪 DRY</span> : null
}
