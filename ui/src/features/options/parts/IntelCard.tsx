import type { ReactNode } from 'react'
import { Panel } from '@/shared/Panel'
import type { Chip } from '../logic/format'
import styles from './Cards.module.css'

interface Props {
  readonly title: string
  readonly aside?: ReactNode
  readonly children: ReactNode
  /** What the card says under its figures, in words; empty while the engine has no value. */
  readonly headline: string
  readonly detail: string
  /** Why figures of the card are missing, in the engine's words. */
  readonly reasons?: readonly { readonly labels: string; readonly reason: string }[]
  readonly chip: Chip | null
  readonly why: string
}

/** One card of the Options page: its figures, then what they say in words, then the chip that says what it leans. `why` is the rule behind the chip, shown on hover. */
export function IntelCard({ title, aside, children, headline, detail, reasons = [], chip, why }: Props) {
  return (
    <Panel title={title} headerRight={aside} className={styles.card} bodyClassName={styles.cardBody}>
      <div className={styles.figures}>{children}</div>
      <div className={styles.says}>
        {headline === '' ? null : <b>{headline}</b>}
        {detail === '' ? null : <p>{detail}</p>}
        {reasons.map((r) => <p key={r.reason} className={styles.reason}><i>{r.labels}:</i> {r.reason}</p>)}
      </div>
      {chip === null ? <span className={styles.chip} data-tone="muted" title={why}>NO LEAN</span> : <span className={styles.chip} data-tone={chip.tone} title={why}>{chip.text}</span>}
    </Panel>
  )
}

/** A figure with its caption. */
export function Figure({ label, value, note, tone }: { readonly label: string; readonly value: string; readonly note?: string | null; readonly tone?: 'good' | 'bad' | 'muted' }) {
  return <div className={styles.figure}><span>{label}</span><b data-tone={tone}>{value}</b>{note ? <small>{note}</small> : null}</div>
}
