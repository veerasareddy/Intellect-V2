import { useState } from 'react'
import type { Decision } from '@/data/decisions'
import { Panel } from '@/shared/Panel'
import { Segmented } from '@/shared/Segmented'
import { useShell } from '@/shared/shell'
import { DecisionDrawer } from '../parts/DecisionDrawer'
import { DecisionLog } from '../parts/DecisionLog'
import { MarketContext } from '../parts/MarketContext'
import { ScannerBoard } from '../parts/ScannerBoard'
import { SignalTape } from '../parts/SignalTape'
import { ViewPills } from '../parts/ViewPills'
import { useDecisionLog, useScanners, useTape } from '../useDecisions'
import { useMarketContext } from '../useMarketContext'
import type { Feed } from '@/shared/useFeed'
import styles from './DecisionsTab.module.css'
type Outcome = 'all' | 'APPROVED' | 'SUPPRESSED'
function Waiting({ feed, what }: { feed: Feed<unknown>; what: string }) {
  if (feed.state === 'failed') return <p className={styles.bad} role="alert">Data unavailable. {what} could not be loaded.</p>
  return feed.state === 'loading' ? <p className={styles.note} role="status">Loading {what.toLowerCase()}…</p> : null
}
const ready = <T,>(feed: Feed<readonly T[]>): readonly T[] => (feed.state === 'ready' ? feed.value : [])
const count = (list: readonly Decision[], outcome: Outcome): number => (outcome === 'all' ? list.length : list.filter((d) => d.outcome === outcome).length)
/** Why each signal did or did not become a trade: the market around the instrument, the scanners, the signals they raised, and every decision. The instrument tabs filter all of it. */
export function DecisionsTab({ onOpenTrade }: { onOpenTrade: (tradeId: string) => void }) {
  const { go, params } = useShell()
  const [outcome, setOutcome] = useState<Outcome>('all')
  const [symbol, setSymbol] = useState(params.get('symbol') ?? 'SPX')
  const [open, setOpen] = useState<string | null>(null)
  const context = useMarketContext(symbol, true)
  const scanners = useScanners(true)
  const tape = useTape(true)
  const log = useDecisionLog(true)
  const decisions = ready(log).filter((d) => d.instrument === symbol)
  const shown = outcome === 'all' ? decisions : decisions.filter((d) => d.outcome === outcome)
  const chart = (d: Decision): void => { go('trade-center', { tab: 'strike', symbol: d.instrument ?? symbol, side: d.direction, contract: d.contract_id ?? '' }) }
  return (
    <div className={styles.grid}>
      {context.state === 'ready' ? <Segmented label="Instrument" options={context.value.instruments.map((i) => ({ key: i, label: i }))} value={symbol} onChange={setSymbol} /> : null}
      <Waiting feed={context} what="The market context" />
      {context.state === 'ready' ? <MarketContext context={context.value} /> : null}
      <Panel title="Scanner Board">
        <Waiting feed={scanners} what="Scanners" />
        <ScannerBoard scanners={ready(scanners).filter((x) => x.instrument === symbol)} onOpenConfig={(id) => { go('config', { section: 'studio', definition: id }) }} />
      </Panel>
      <Panel title="Signal Tape">
        <Waiting feed={tape} what="Signals" />
        {tape.state === 'ready' ? <SignalTape rows={tape.value.filter((r) => r.instrument === symbol)} onOpen={setOpen} /> : null}
      </Panel>
      <Panel title="Decision Log" headerRight={
        <ViewPills label="Outcome" current={outcome} onChange={setOutcome} pills={[
          { key: 'all', label: 'All', count: count(decisions, 'all') },
          { key: 'APPROVED', label: 'Approved', count: count(decisions, 'APPROVED') },
          { key: 'SUPPRESSED', label: 'Suppressed', count: count(decisions, 'SUPPRESSED'), muted: true },
        ]} />}>
        <Waiting feed={log} what="Decisions" />
        {log.state === 'ready' ? <DecisionLog decisions={shown} onOpen={setOpen} onChart={chart} /> : null}
      </Panel>
      <DecisionDrawer id={open} onClose={() => { setOpen(null) }} onOpenTrade={(id) => { setOpen(null); onOpenTrade(id) }} />
    </div>
  )
}
