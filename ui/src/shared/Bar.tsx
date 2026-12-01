import { useCssVar } from './useCssVar'
import styles from './Bar.module.css'
/** A horizontal fill from 0 to 100 percent. */
export function Bar({ pct, tone }: { pct: number; tone: 'gold' | 'good' | 'bad' }) {
  const ref = useCssVar<HTMLSpanElement>('--w', `${String(Math.max(0, Math.min(100, pct)))}%`)
  return <span className={styles.track}><span ref={ref} className={styles.fill} data-tone={tone} /></span>
}
