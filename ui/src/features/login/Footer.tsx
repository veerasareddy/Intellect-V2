import { Icon } from '@/shared/Icon'
import styles from './Footer.module.css'

export function Tagline() {
  return (
    <div className={styles.tagline}>
      <div className={styles.motto}>Elite Algorithmic Trading</div>
    </div>
  )
}

export function Corners({ versionLabel }: { versionLabel: string }) {
  return (
    <>
      <div className={`${styles.corner} ${styles.left}`}><Icon name="shield" size={8} strokeWidth={2} /> Runs on this computer</div>
      {versionLabel !== '' && <div className={`${styles.corner} ${styles.right}`}>{versionLabel}</div>}
    </>
  )
}
