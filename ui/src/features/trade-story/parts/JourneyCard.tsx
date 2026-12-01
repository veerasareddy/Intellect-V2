import type { StoryCard } from '@/data/decisions'
import { etClockMs } from '@/shared/etTime'
import { formatValue } from '../logic/value'
import { Chips } from './Chips'
import styles from './JourneyCard.module.css'
const CHECK_MARK = { true: '✓', false: '✕', null: '–' } as const
const CHECK_WORD = { true: 'passed', false: 'failed', null: 'not used' } as const
interface JourneyCardProps { readonly card: StoryCard; readonly n: number; readonly gap: string | null }
/** One stage of the trade: what happened, when, the checks it ran and the arithmetic behind its numbers. */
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
        {card.checks.length ? (
          <ul className={styles.checks} aria-label={`${card.title} conditions`}>
            {card.checks.map((c) => (
              <li key={c.label} data-ok={String(c.ok)}>
                <span className={styles.mark} aria-hidden="true">{CHECK_MARK[String(c.ok) as keyof typeof CHECK_MARK]}</span>
                <span className={styles.what}>{c.label}</span>
                <span className={styles.sr}>{CHECK_WORD[String(c.ok) as keyof typeof CHECK_WORD]}</span>
                <span className={styles.detail}>{c.detail}</span>
              </li>
            ))}
          </ul>
        ) : null}
        {card.math.length ? (
          <table className={styles.math}>
            <tbody>
              {card.math.map((m) => <tr key={m.label}><th scope="row">{m.label}</th><td data-tone={m.tone}>{formatValue(m.value)}</td><td className={styles.note}>{m.note}</td></tr>)}
            </tbody>
          </table>
        ) : null}
        {card.callouts.map((c) => <p key={c.text} className={styles.callout} data-tone={c.tone} role="note">{c.tone === 'info' ? 'ℹ' : '⚠'} {c.text}</p>)}
      </section>
    </li>
  )
}
