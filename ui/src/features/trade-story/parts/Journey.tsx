import type { StoryCard } from '@/data/decisions'
import { gapBetween } from '../logic/value'
import { JourneyCard } from './JourneyCard'
import styles from './Journey.module.css'
/** The trade as numbered stages, from the signal to the receipt, each with the time since the stage before. */
export function Journey({ cards }: { cards: readonly StoryCard[] }) {
  if (cards.length === 0) return <p className={styles.none}>Nothing has been recorded for this trade yet.</p>
  return (
    <ol className={styles.list} aria-label="Trade journey">
      {cards.map((c, i) => <JourneyCard key={c.key} card={c} n={i + 1} gap={i === 0 ? null : gapBetween(cards[i - 1]?.ts ?? null, c.ts)} />)}
    </ol>
  )
}
