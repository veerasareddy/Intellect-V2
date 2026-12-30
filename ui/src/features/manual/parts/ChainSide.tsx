import type { ChainOption } from '@/contract/types'
import { written } from '@/shared/decimal'
import { FlashPrice } from '@/shared/FlashPrice'
import type { EntryKey, Right } from '../logic/ticket'
import styles from './ChainSide.module.css'

/** `held`: the quantity of each position in this contract, as the engine sent it; null where there is none. */
export interface Marks { readonly held: string | null; readonly working: number }
interface SideProps {
  /** Null where the chain has no contract on this side of the strike. */
  readonly o: ChainOption | null
  readonly right: Right
  /** "Call 6005". */
  readonly name: string
  /** "SPX 6005 Call". */
  readonly label: string
  readonly itm: boolean
  readonly chosen: boolean
  readonly marks: Marks
  readonly onLoad: (entry?: EntryKey) => void
  readonly onChart: () => void
}
const MOXY = { BULL: { tone: 'bull', words: 'Moxy bullish' }, BEAR: { tone: 'bear', words: 'Moxy bearish' }, NONE: { tone: 'none', words: 'Moxy not known yet' } } as const

function Quote({ price, kind, name, watch, onClick }: { price: string | null; kind: 'bid' | 'ask'; name: string; watch: boolean; onClick: () => void }) {
  // The ticket takes the price of the chain at that moment, so none is promised here.
  const says = price === null ? `${name}, no ${kind}` : `${name}, ${kind} ${written(price)}: load it`
  return (
    <button type="button" className={styles.quote} aria-label={says} disabled={price === null} onClick={onClick}>
      {price === null ? '—' : <FlashPrice value={Number(price)} kind={kind} watch={watch} />}
    </button>
  )
}

function Delta({ o, name, onClick }: { o: ChainOption | null; name: string; onClick: () => void }) {
  const text = written(o?.delta ?? null)
  return <button type="button" className={styles.delta} aria-label={`${name}, delta ${text}: load it`} disabled={o === null} onClick={onClick}>{text}</button>
}

function Held({ marks }: { readonly marks: Marks }) {
  if (marks.held === null && marks.working === 0) return null
  return <span className={styles.marks}>{marks.held === null ? null : <b data-kind="held" title={`${marks.held} held`}>▲{marks.held}</b>}{marks.working > 0 ? <b data-kind="working" title={`${String(marks.working)} working`}>◷{marks.working}</b> : null}</span>
}

/**
 * One side of a strike: its delta, bid and ask. Each is its own button. The delta loads the contract; the ask loads it priced at the
 * ask (buy now); the bid loads it priced at the bid (wait for the market to come to you). Nothing is sent by a click here.
 */
export function ChainSide({ o, right, name, label, itm, chosen, marks, onLoad, onChart }: SideProps) {
  const watched = chosen || marks.held !== null || marks.working > 0
  const delta = <Delta o={o} name={name} onClick={() => { onLoad() }} />
  const bid = <Quote price={o?.bid ?? null} kind="bid" name={name} watch={watched} onClick={() => { onLoad('BID') }} />
  const ask = <Quote price={o?.ask ?? null} kind="ask" name={name} watch={watched} onClick={() => { onLoad('ASK') }} />
  const moxy = MOXY[o?.moxy ?? 'NONE']
  return (
    <div className={styles.side} role="gridcell" data-right={right} data-chosen={chosen} data-itm={itm}>
      {right === 'C' ? <>{delta}{bid}{ask}</> : <>{bid}{ask}{delta}</>}
      <span className={styles.moxy} data-moxy={moxy.tone} role="img" aria-label={moxy.words} title={moxy.words} />
      <Held marks={marks} />
      <button type="button" className={styles.chart} aria-label={`Open the chart of ${label}`} title={`Chart ${label}`} disabled={o === null} onClick={onChart}>📈</button>
    </div>
  )
}
