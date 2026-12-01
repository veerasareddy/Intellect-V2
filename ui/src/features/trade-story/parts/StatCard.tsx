import type { ReactNode } from 'react'
import styles from './StatCard.module.css'
export type Tone = 'good' | 'bad' | 'gold' | 'info' | 'warn' | 'none'
interface StatCardProps {
  readonly label: string
  readonly value: ReactNode
  readonly sub?: string | undefined
  readonly tone: Tone
  readonly icon?: string | undefined
  readonly compact?: boolean
}
/** A figure with its caption and a one-line note. The tone colours the figure and the top hairline. */
export function StatCard({ label, value, sub, tone, icon, compact = false }: StatCardProps) {
  return (
    <div className={styles.card} data-tone={tone} data-compact={compact}>
      {icon ? <span className={styles.icon} aria-hidden="true">{icon}</span> : null}
      <div className={styles.label}>{label}</div>
      <div className={styles.value}>{value}</div>
      {sub ? <div className={styles.sub}>{sub}</div> : null}
    </div>
  )
}
