// What a page of 28 F1a says while nothing is set up (REQ-UI-060): no broker is linked and no day is
// played, both as the engine says, and the next step with its link. Facts, never a fault: a broker that
// was never linked is not offline. The Studio names its own next step, and Spreads and Wealth follow
// with their milestones.
import { useState } from 'react'
import { venuesEngine } from '@/data/venues'
import { noBrokerLinked } from '@/shared/figures'
import { useAsked } from '@/shared/useAsked'
import { usePlayer } from '../player/context'
import type { PageKey } from '../route'
import styles from './NextStep.module.css'
/** How often the brokers are asked about while the line can stand. */
const EVERY_MS = 5000
const SAMPLE_DAY: ReadonlySet<PageKey> = new Set(['dashboard', 'options-intelligence', 'positions', 'portfolio-risk', 'trade-center', 'review', 'manual-orders'])
export function NextStep({ page }: { readonly page: PageKey }) {
  const player = usePlayer()
  const [ask] = useState(venuesEngine)
  // While a day is loaded, or nobody knows yet whether one is, the banner of the day speaks.
  const noDay = player !== null && player.known && player.loaded === null
  const venues = useAsked(ask, EVERY_MS, noDay)
  const unlinked = venues.problem === null && venues.data !== null && noBrokerLinked(venues.data.venues)
  if (!noDay || !unlinked || !SAMPLE_DAY.has(page)) return null
  return (
    <p className={styles.step} role="note" aria-label="Not set up yet">
      No broker is linked and no day is being played, so this page has nothing to show yet.{' '}
      <a className={styles.link} href="#player">Try a sample day</a>
    </p>
  )
}
