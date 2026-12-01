import { Panel } from '@/shared/Panel'
import { useStory } from '../useStory'
import { Chips } from './Chips'
import { Dissection } from './Dissection'
import { Journey } from './Journey'
import { ReceiptTable } from './ReceiptTable'
import { StoryHero } from './StoryHero'
import { Waterfall } from './Waterfall'
import styles from './StorySections.module.css'
/** One trade, told three ways: the journey stage by stage, where the time went, and every single step. */
export function StorySections({ tradeId }: { tradeId: string }) {
  const feed = useStory(tradeId)
  if (feed.state === 'loading') return <p className={styles.note} role="status">Loading the trade story…</p>
  if (feed.state === 'failed') return <p className={styles.bad} role="alert">Data unavailable. The trade story could not be loaded.</p>
  const { header, cards, waterfall, market, decision, receipt, phases, steps } = feed.value
  return (
    <div className={styles.stack}>
      {feed.stale ? <p className={styles.warn}>Showing the last story received. The latest update failed.</p> : null}
      <StoryHero header={header} />
      {decision ? null : <p className={styles.note}>{receipt.origin === 'MANUAL' ? 'This trade was entered by hand, so there is no signal or gate to show: the story starts when it was planned.' : 'No decision record is stored for this trade, so the signal and its gates are not shown: the story starts when it was planned.'}</p>}
      <Panel title="The journey"><Journey cards={cards} /></Panel>
      <div className={styles.pair}>
        <Panel title="Where the time went"><Waterfall waterfall={waterfall} /></Panel>
        <Panel title="Market at the decision">{market.length ? <Chips chips={market} /> : <p className={styles.note}>The market was not recorded with this trade.</p>}</Panel>
      </div>
      <Panel title="Every step, to the millisecond"><Dissection phases={phases} steps={steps} /></Panel>
      <Panel title="Configured versus observed"><ReceiptTable receipt={receipt} /></Panel>
    </div>
  )
}
