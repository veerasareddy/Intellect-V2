import type { ReactNode } from 'react'
import styles from './KeyValueRow.module.css'

export type Tone = 'good' | 'warn' | 'bad' | 'muted'

interface RowProps {
  readonly label: string
  readonly tone?: Tone | undefined
  readonly children: ReactNode
}

/** One "label … value" line inside a panel. */
export function KeyValueRow({ label, tone, children }: RowProps) {
  return (
    <div className={styles.row}>
      <span className={styles.key}>{label}</span>
      <span className={styles.value} data-tone={tone}>{children}</span>
    </div>
  )
}
