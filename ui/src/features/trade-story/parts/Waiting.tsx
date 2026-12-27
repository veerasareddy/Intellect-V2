import { Stale } from '@/shared/Stale'
import type { Asked } from '@/shared/useAsked'
import styles from './Waiting.module.css'

interface WaitingProps { readonly asked: Asked<unknown>; readonly everyMs: number; readonly what: string }

/** What is said in place of a part that has no answer yet, and beside one whose answer is old. */
export function Waiting({ asked, everyMs, what }: WaitingProps) {
  if (asked.data !== null) return <Stale asked={asked} everyMs={everyMs} className={styles.note} />
  if (asked.problem !== null) return <p className={styles.bad} role="alert">Data unavailable. {what} could not be loaded. {asked.problem}</p>
  return <p className={styles.note} role="status">Loading {what.toLowerCase()}…</p>
}
