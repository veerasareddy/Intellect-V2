import { Icon } from '@/shared/Icon'
import styles from './Footer.module.css'

export function Tagline() {
  return (
    <div className={styles.tagline}>
      <div className={styles.motto}>Elite Algorithmic Trading</div>
      <div className={styles.powered}>
        <span className={styles.hex}>⬡</span>
        <span>Powered by</span>
        <span className={styles.broker}>Interactive Brokers</span>
        <span className={styles.hex}>⬡</span>
      </div>
    </div>
  )
}

export function Corners({ versionLabel }: { versionLabel: string }) {
  return (
    <>
      <div className={`${styles.corner} ${styles.left}`}><Icon name="shield" size={8} strokeWidth={2} /> Encrypted · Local Only</div>
      {versionLabel !== '' && <div className={`${styles.corner} ${styles.right}`}>{versionLabel}</div>}
    </>
  )
}
