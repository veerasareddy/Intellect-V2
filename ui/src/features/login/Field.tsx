import type { ReactNode } from 'react'
import { Icon } from '@/shared/Icon'
import type { IconName } from '@/shared/icons'
import styles from './Field.module.css'

interface FieldProps {
  readonly id: string
  readonly label: string
  readonly icon: IconName
  readonly filled: boolean
  readonly children: ReactNode
}

/** A labelled box that holds one input (and optionally a button beside it). */
export function Field({ id, label, icon, filled, children }: FieldProps) {
  return (
    <div className={styles.field}>
      <label className={styles.label} htmlFor={id}><Icon name={icon} size={8} strokeWidth={2.5} /> {label}</label>
      <div className={styles.box} data-filled={filled}>{children}</div>
    </div>
  )
}
