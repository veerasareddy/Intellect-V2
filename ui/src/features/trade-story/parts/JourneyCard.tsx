import { etClockMs } from '@/shared/etTime'
import type { Card, Check } from '../story/view'
import { Chips } from './Chips'
import styles from './JourneyCard.module.css'
const mark = (ok: Check['ok']): string => (ok === null ? '–' : ok ? '✓' : '✕')
const word = (ok: Check['ok']): string => (ok === null ? 'not used' : ok ? 'passed' : 'failed')

function Checks({ card }: { readonly card: Card }) {
  if (card.checks.length === 0) return null
  return (
    <ul className={styles.checks} aria-label={`${card.title} conditions`}>
      {card.checks.map((c, i) => (
        <li key={`${String(i)} ${c.label}`} data-ok={String(c.ok)}>
          <span className={styles.mark} aria-hidden="true">{mark(c.ok)}</span>
          <span className={styles.what}>{c.label}</span>
          <span className={styles.sr}>{word(c.ok)}</span>
          <span className={styles.detail}>{c.detail}</span>
        </li>
      ))}
    </ul>
  )
}

interface JourneyCardProps { readonly card: Card; readonly n: number; readonly gap: string | null }
/** One stage of the trade: what happened, when, the checks it ran and the figures the engine recorded. */
export function JourneyCard({ card, n, gap }: JourneyCardProps) {
  return (
    <li className={styles.item}>
      <span className={styles.badge} data-tone={card.tone} aria-hidden="true">{n}</span>
      <section className={styles.card} data-tone={card.tone} aria-label={card.title}>
        <header className={styles.head}>
          <h3 className={styles.title}><span aria-hidden="true">{card.icon}</span> {card.title}</h3>
          {card.ts ? <time className={styles.time} dateTime={card.ts}>{etClockMs(card.ts)}</time> : null}
          {gap ? <span className={styles.gap} title="Time since the stage before">{gap}</span> : null}
        </header>
        <Chips chips={card.chips} />
        <Checks card={card} />
        {card.math.length ? (
          <table className={styles.math}>
            <tbody>{card.math.map((m, i) => <tr key={`${String(i)} ${m.label}`}><th scope="row">{m.label}</th><td>{m.value}</td></tr>)}</tbody>
          </table>
        ) : null}
        {card.callouts.map((text) => <p key={text} className={styles.callout} data-tone="warn" role="note">⚠ {text}</p>)}
      </section>
    </li>
  )
}
