import type { DecisionDetail, TracedStage } from '@/contract/types'
import type { DecisionLogEngine } from '@/data/decisionLog'
import { DirectionChip } from '@/shared/DirectionChip'
import { Drawer } from '@/shared/Drawer'
import { etClock } from '@/shared/etTime'
import { useDecision } from '../useDecisions'
import { UNTIL_CHANGE } from '../news'
import { spoken, STAGES } from '../logic/names'
import { currencyIn, took } from '../logic/values'
import { BOOK, conditionRows, contractWords, OUTCOME } from '../logic/words'
import { GateList } from './GateList'
import { MarketAtDecision } from './MarketAtDecision'
import { Waiting } from './Waiting'
import styles from './DecisionDrawer.module.css'

type Entry = readonly [string, string]

const spent = (t: TracedStage): Entry => [STAGES[t.stage], t.took_us === null ? '—' : took(t.took_us)]

function Facts({ title, entries }: { readonly title: string; readonly entries: readonly Entry[] }) {
  if (entries.length === 0) return null
  return <><h3 className={styles.h}>{title}</h3><dl className={styles.meta}>{entries.map(([k, v], at) => <div key={`${String(at)} ${k}`}><dt>{k}</dt><dd>{v}</dd></div>)}</dl></>
}

function Body({ d, onOpenTrade }: { readonly d: DecisionDetail; readonly onOpenTrade: (tradeId: string) => void }) {
  const tradeId = d.trade_id
  return (
    <div>
      <div className={styles.summary} data-outcome={d.outcome}>
        <div className={styles.outcome}>{OUTCOME[d.outcome]}</div>
        <div className={styles.reason}>{d.ended_by?.message ?? (d.outcome === 'APPROVED' ? 'All gates passed.' : '—')}</div>
      </div>
      <dl className={styles.meta}>
        <div><dt>Time</dt><dd>{etClock(d.at)}</dd></div>
        <div><dt>Scanner</dt><dd>{d.scanner?.name ?? '—'}</dd></div>
        <div><dt>Strategy</dt><dd>{d.strategy?.name ?? '—'}</dd></div>
        <div><dt>Contract</dt><dd>{contractWords(d.contract)}</dd></div>
        <div><dt>Side</dt><dd><DirectionChip direction={d.side} words="option" /></dd></div>
        <div><dt>Book</dt><dd>{BOOK[d.book]}</dd></div>
      </dl>
      {tradeId === null ? null : <button type="button" className={styles.trade} onClick={() => { onOpenTrade(tradeId) }}>Open the trade →</button>}
      <h3 className={styles.h}>Market at the decision</h3>
      <MarketAtDecision decision={d} />
      <h3 className={styles.h}>Gates, in the order they were checked</h3>
      <GateList gates={d.gates} />
      {d.vog === null ? null : <Facts title="VOG" entries={[['Answer', spoken(d.vog)]]} />}
      <Facts title="Indicators at the signal" entries={conditionRows(d.signal, currencyIn(d.gates.flatMap((g) => Object.values(g.values))))} />
      <Facts title="Time spent per stage" entries={d.trace.map(spent)} />
    </div>
  )
}

interface DecisionDrawerProps {
  readonly log: DecisionLogEngine
  readonly id: string | null
  readonly onClose: () => void
  readonly onOpenTrade: (tradeId: string) => void
}

/** One decision in full: the outcome, every gate with the values it compared, the readings at the signal and the timings. */
export function DecisionDrawer({ log, id, onClose, onOpenTrade }: DecisionDrawerProps) {
  const asked = useDecision(log, id)
  return (
    <Drawer open={id !== null} title="Decision" onClose={onClose}>
      {id === null ? null : <Waiting asked={asked} everyMs={UNTIL_CHANGE} what="This decision" />}
      {asked.data === null ? null : <Body d={asked.data} onOpenTrade={onOpenTrade} />}
    </Drawer>
  )
}
