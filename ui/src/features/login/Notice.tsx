import type { ReactNode } from 'react'
import { Icon } from '@/shared/Icon'
import type { IconName } from '@/shared/icons'
import styles from './Notice.module.css'

type NoticeTone = 'info' | 'warn' | 'error'

interface NoticeProps {
  readonly tone: NoticeTone
  readonly icon: IconName
  readonly spin?: boolean
  readonly role?: 'alert' | 'status'
  readonly children: ReactNode
}

/** One banner inside the card. Colour follows the tone; the icon and text carry the meaning too. */
export function Notice({ tone, icon, spin = false, role = 'status', children }: NoticeProps) {
  return (
    <div className={styles.notice} data-tone={tone} role={role}>
      <Icon name={icon} size={13} strokeWidth={2.2} className={spin ? styles.spin : styles.icon} />
      <div className={styles.text}>{children}</div>
    </div>
  )
}
