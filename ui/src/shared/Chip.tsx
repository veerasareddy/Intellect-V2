import type { ReactNode } from 'react'
import styles from './Chip.module.css'

export type ChipTone = 'neutral' | 'live' | 'warn' | 'offline'

/** A small status pill. The text says what it means; the colour only reinforces it. */
export function Chip({ tone = 'neutral', children }: { tone?: ChipTone; children: ReactNode }) {
  return <span className={styles.chip} data-tone={tone}>{children}</span>
}
