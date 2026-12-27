import { useState } from 'react'
import type { DecisionRow, SignalTape as SignalTapeAnswer } from '@/contract/types'
import { NeedsApp } from '@/shared/NeedsApp'
import { Panel } from '@/shared/Panel'
import { Segmented } from '@/shared/Segmented'
import { useShell } from '@/shared/shell'
import { DecisionDrawer } from '../parts/DecisionDrawer'
import { DecisionLog } from '../parts/DecisionLog'
import { MarketContext } from '../parts/MarketContext'
import { Newest } from '../parts/Newest'
import { ScannerBoard } from '../parts/ScannerBoard'
import { SignalTape } from '../parts/SignalTape'
import { ViewPills } from '../parts/ViewPills'
import { Waiting } from '../parts/Waiting'
import { CONTEXT_MS, useEngines, useLog, type Engines } from '../useDecisions'
import { UNTIL_CHANGE } from '../news'
import styles from './DecisionsTab.module.css'

/** What can be traded (ADR-0023). */
const INSTRUMENTS = ['SPX', 'SPY', 'QQQ']
type Outcome = 'all' | DecisionRow['outcome']

/** Null while there is no list to count. */
const count = (list: readonly DecisionRow[] | null, outcome: Outcome): number | null =>
  (list === null ? null : outcome === 'all' ? list.length : list.filter((d) => d.outcome === outcome).length)

function Outcomes({ list, current, onChange }: { readonly list: readonly DecisionRow[] | null; readonly current: Outcome; readonly onChange: (next: Outcome) => void }) {
  return (
    <ViewPills label="Outcome" current={current} onChange={onChange} pills={[
      { key: 'all', label: 'All', count: count(list, 'all') },
      { key: 'APPROVED', label: 'Approved', count: count(list, 'APPROVED') },
      { key: 'NO_TRADE', label: 'No trade', count: count(list, 'NO_TRADE'), muted: true },
      { key: 'SUPPRESSED', label: 'Suppressed', count: count(list, 'SUPPRESSED'), muted: true },
    ]} />
  )
}

/** The tape of one instrument. The engine cuts the tape of all of them, so a cut one can hold none of this one. */
function Tape({ tape, symbol, onOpen }: { readonly tape: SignalTapeAnswer; readonly symbol: string; readonly onOpen: (decisionId: string) => void }) {
  const rows = tape.signals.filter((r) => r.instrument === symbol)
  const cut = tape.more ? `None of ${symbol} among the newest ${String(tape.signals.length)} signals. There are older ones.` : null
  return (
    <>
      <SignalTape rows={rows} cut={cut} onOpen={onOpen} />
      {rows.length === 0 ? null : <Newest of={tape} rows={(list) => list.signals} />}
    </>
  )
}

function Log({ engines, onOpenTrade }: { readonly engines: Engines; readonly onOpenTrade: (tradeId: string) => void }) {
  const { go, params } = useShell()
  const asked = params.get('symbol')
  const [symbol, setSymbol] = useState(asked !== null && INSTRUMENTS.includes(asked) ? asked : 'SPX')
  const [outcome, setOutcome] = useState<Outcome>('all')
  const [open, setOpen] = useState<string | null>(null)
  const { context, scanners, tape, decisions } = useLog(engines, symbol)
  const known = decisions.data?.decisions ?? null
  const all = known ?? []
  const shown = outcome === 'all' ? all : all.filter((d) => d.outcome === outcome)
  const chart = (d: DecisionRow): void => { go('trade-center', { tab: 'strike', symbol: d.instrument, side: d.side, contract: d.contract_id ?? '' }) }
  return (
    <div className={styles.grid}>
      <Segmented label="Instrument" options={INSTRUMENTS.map((i) => ({ key: i, label: i }))} value={symbol} onChange={setSymbol} />
      <Waiting asked={context} everyMs={CONTEXT_MS} what="The market context" />
      {context.data !== null ? <MarketContext context={context.data} /> : null}
      <Panel title="Scanner Board">
        <Waiting asked={scanners} everyMs={UNTIL_CHANGE} what="Scanners" />
        {scanners.data !== null ? <ScannerBoard scanners={scanners.data.scanners.filter((s) => s.instrument === symbol)} onOpenConfig={(id) => { go('config', { section: 'studio', definition: id }) }} /> : null}
      </Panel>
      <Panel title="Signal Tape">
        <Waiting asked={tape} everyMs={UNTIL_CHANGE} what="Signals" />
        {tape.data !== null ? <Tape tape={tape.data} symbol={symbol} onOpen={setOpen} /> : null}
      </Panel>
      <Panel title="Decision Log" headerRight={
        <Outcomes list={known} current={outcome} onChange={setOutcome} />}>
        <Waiting asked={decisions} everyMs={UNTIL_CHANGE} what="Decisions" />
        {decisions.data !== null ? <DecisionLog decisions={shown} onOpen={setOpen} onChart={chart} onTrade={onOpenTrade} /> : null}
        <Newest of={decisions.data} rows={(list) => list.decisions} />
      </Panel>
      <DecisionDrawer log={engines.log} id={open} onClose={() => { setOpen(null) }} onOpenTrade={(id) => { setOpen(null); onOpenTrade(id) }} />
    </div>
  )
}

/** Why each signal did or did not become a trade: the market around the instrument, the scanners, the signals they raised, and every decision. The instrument tabs filter all of it. */
export function DecisionsTab({ onOpenTrade }: { readonly onOpenTrade: (tradeId: string) => void }) {
  const engines = useEngines()
  return engines === null ? <NeedsApp title="Decisions" /> : <Log engines={engines} onOpenTrade={onOpenTrade} />
}
