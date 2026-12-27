import { gapBetween } from '../logic/delta'
import type { Card } from '../story/view'
import { JourneyCard } from './JourneyCard'
import styles from './Journey.module.css'

interface Numbered { readonly card: Card; readonly n: number; readonly gap: string | null }

/** Gates that stand one after the other and ended nothing are one run; every other card is its own. */
function runsOf(cards: readonly Card[]): readonly (readonly Numbered[])[] {
  const runs: Numbered[][] = []
  cards.forEach((card, i) => {
    const one = { card, n: i + 1, gap: i === 0 ? null : gapBetween(cards[i - 1]?.ts ?? null, card.ts) }
    const open = runs.at(-1)
    if (card.fold !== undefined && open?.[0]?.card.fold !== undefined) open.push(one)
    else runs.push([one])
  })
  return runs
}

const checks = (n: number): string => `${String(n)} ${n === 1 ? 'check' : 'checks'}`

function counted(run: readonly Numbered[]): string {
  const passed = run.filter((one) => one.card.fold === 'passed').length
  const unused = run.length - passed
  return [passed > 0 ? `${checks(passed)} passed` : null, unused > 0 ? `${checks(unused)} not used` : null].filter((part) => part !== null).join(' · ')
}

const card = ({ card: c, n, gap }: Numbered) => <JourneyCard key={c.key} card={c} n={n} gap={gap} />

/** The trade as numbered stages, from the signal to the receipt, each with the time since the stage before. */
export function Journey({ cards }: { readonly cards: readonly Card[] }) {
  if (cards.length === 0) return <p className={styles.none}>Nothing has been recorded for this trade yet.</p>
  return (
    <ol className={styles.list} aria-label="Trade journey">
      {runsOf(cards).map((run) => (run[0]?.card.fold === undefined ? run.map(card) : (
        <li key={`folded ${run[0].card.key}`}>
          <details className={styles.folded}>
            <summary>{counted(run)}</summary>
            <ol className={styles.list}>{run.map(card)}</ol>
          </details>
        </li>
      )))}
    </ol>
  )
}
