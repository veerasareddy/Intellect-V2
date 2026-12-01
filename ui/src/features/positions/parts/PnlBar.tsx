import { useCssVar } from '@/shared/useCssVar'
import styles from './PnlBar.module.css'
const FULL_AT_PCT = 50
/** A small bar for how far a position is up or down; it fills at 50 percent either way. */
export function PnlBar({ pct }: { pct: number }) {
  const ref = useCssVar<HTMLSpanElement>('--w', `${String(Math.min(100, (Math.abs(pct) / FULL_AT_PCT) * 100))}%`)
  return <span className={styles.track} aria-hidden="true"><span ref={ref} className={styles.fill} data-sign={pct >= 0 ? 'up' : 'down'} /></span>
}
