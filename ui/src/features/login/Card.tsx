import type { ReactNode } from 'react'
import styles from './Card.module.css'

/** The glass card: rotating aurora border, gold hairline and corner brackets. */
export function Card({ shake, lede, inApp, children }: { shake: boolean; lede: string; inApp: boolean; children: ReactNode }) {
  return (
    <div className={styles.wrap} data-shake={shake}>
      <div className={styles.aurora}><div className={styles.auroraSpin} /></div>
      <div className={styles.body} data-app={inApp}>
        <span className={styles.hairline} />
        <span className={`${styles.corner} ${styles.tl}`} />
        <span className={`${styles.corner} ${styles.tr}`} />
        <span className={`${styles.corner} ${styles.bl}`} />
        <span className={`${styles.corner} ${styles.br}`} />
        <div className={styles.heading}>
          <div className={styles.badge}>Secure Access</div>
          <div className={styles.lede}>{lede}</div>
        </div>
        {children}
      </div>
    </div>
  )
}
