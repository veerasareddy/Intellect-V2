import type { Statistics } from '@/contract/types'
import styles from './Waiting.module.css'

/** What the figures leave out, so that no figure passes for the whole. */
export function LeftOut({ figures }: { readonly figures: Statistics }) {
  const { provisional, other_currency: other } = figures
  return (
    <>
      {provisional > 0 ? <p className={styles.note} role="status">{provisional} with a provisional receipt: not in these figures.</p> : null}
      {other > 0 ? <p className={styles.note} role="status">{other} in another currency: not in these figures.</p> : null}
    </>
  )
}
