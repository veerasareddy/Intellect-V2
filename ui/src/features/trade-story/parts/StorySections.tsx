import { useMemo } from 'react'
import { NeedsApp } from '@/shared/NeedsApp'
import { Panel } from '@/shared/Panel'
import { cardsOf } from '../story/cards'
import { expiredAs, ownerManages } from '../story/ending'
import { spansOf } from '../story/spans'
import { changesAfterEntry, PHASES, stepsOf } from '../story/steps'
import { UNTIL_CHANGE } from '../news'
import { currencyOf, useStory, useStoryEngines, type StoryEngines, type StoryRecord } from '../story/useStory'
import { Dissection } from './Dissection'
import { Journey } from './Journey'
import { MarketAtDecision } from './MarketAtDecision'
import { ReceiptTable } from './ReceiptTable'
import { StoryHero } from './StoryHero'
import { Waiting } from './Waiting'
import { Waterfall } from './Waterfall'
import styles from './StorySections.module.css'

const noDecision = (origin: string): string =>
  origin === 'STRATEGY'
    ? 'No decision record is stored for this trade, so the signal and its gates are not shown: the story starts when it was planned.'
    : 'This trade was not decided by the engine, so there is no signal or gate to show: the story starts with its record.'

function Told({ record }: { readonly record: StoryRecord }) {
  const { trade, events, configReceipt, decision, receipts } = record
  const currency = useMemo(() => currencyOf(record), [record])
  const cards = useMemo(() => cardsOf({ events, trade, currency }, decision, receipts), [events, trade, decision, receipts, currency])
  const steps = useMemo(() => stepsOf(events, decision, currency), [events, decision, currency])
  const changes = useMemo(() => changesAfterEntry(events, currency), [events, currency])
  return (
    <>
      <StoryHero trade={trade} currency={currency} expired={expiredAs(events)} managed={ownerManages(events)} />
      {decision ? null : <p className={styles.note}>{noDecision(trade.origin)}</p>}
      <Panel title="The journey"><Journey cards={cards} /></Panel>
      <div className={styles.pair}>
        <Panel title="Where the time went"><Waterfall trace={decision?.trace ?? []} signalToFillMs={trade.signal_to_fill_ms} spans={spansOf(events)} /></Panel>
        <Panel title="Market at the decision"><MarketAtDecision decision={decision} /></Panel>
      </div>
      <Panel title="Every step, to the millisecond"><Dissection phases={PHASES} steps={steps} /></Panel>
      <Panel title="Configured versus observed"><ReceiptTable receipt={configReceipt} trade={trade} decision={decision} changes={changes} currency={currency} /></Panel>
    </>
  )
}

function Story({ engines, tradeId }: { readonly engines: StoryEngines; readonly tradeId: string }) {
  const asked = useStory(engines, tradeId)
  return (
    <div className={styles.stack}>
      <Waiting asked={asked} everyMs={UNTIL_CHANGE} what="The trade story" />
      {asked.data === null ? null : <Told record={asked.data} />}
    </div>
  )
}

/** One trade, told three ways: the journey stage by stage, where the time went, and every single step. */
export function StorySections({ tradeId }: { readonly tradeId: string }) {
  const engines = useStoryEngines()
  return engines === null ? <NeedsApp title="Trade story" /> : <Story engines={engines} tradeId={tradeId} />
}
