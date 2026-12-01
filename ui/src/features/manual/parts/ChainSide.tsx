import type { ChainRowView, OptionView } from '@/data/manual'
import type { EntryKey, Right } from '../logic/ticket'
import { FlashPrice } from '@/shared/FlashPrice'
import styles from './ChainSide.module.css'
export interface Marks { readonly qty: number; readonly working: number }
interface SideProps {
  readonly o: OptionView
  readonly right: Right
  readonly row: ChainRowView
  readonly chosen: boolean
  readonly marks: Marks
  readonly onLoad: (right: Right, strike: number, entry?: EntryKey) => void
  readonly onChart: (right: Right, strike: number) => void
}
const MOXY: Readonly<Record<string, string>> = { bull: 'Moxy bullish', bear: 'Moxy bearish', warming: 'Moxy warming up' }
/**
 * One side of a strike: its delta, bid and ask. Each is its own button. The delta loads the contract; the ask loads it priced at the
 * ask (buy now); the bid loads it priced at the bid (wait for the market to come to you). Nothing is sent by a click here.
 */
export function ChainSide({ o, right, row, chosen, marks, onLoad, onChart }: SideProps) {
  const name = `${right === 'C' ? 'Call' : 'Put'} ${String(row.strike)}`
  const watched = chosen || marks.qty > 0 || marks.working > 0
  const delta = <button type="button" className={styles.delta} aria-label={`${name}, delta ${o.delta.toFixed(2)}: load it`} onClick={() => { onLoad(right, row.strike) }}>{o.delta.toFixed(2)}</button>
  const bid = <button type="button" className={styles.quote} aria-label={`${name}, bid ${o.bid.toFixed(2)}: load it priced at the bid`} onClick={() => { onLoad(right, row.strike, 'BID') }}><FlashPrice value={o.bid} kind="bid" watch={watched} /></button>
  const ask = <button type="button" className={styles.quote} aria-label={`${name}, ask ${o.ask.toFixed(2)}: load it priced at the ask`} onClick={() => { onLoad(right, row.strike, 'ASK') }}><FlashPrice value={o.ask} kind="ask" watch={watched} /></button>
  return (
    <div className={styles.side} data-right={right} data-chosen={chosen} data-itm={o.itm}>
      {right === 'C' ? <>{delta}{bid}{ask}</> : <>{bid}{ask}{delta}</>}
      <span className={styles.moxy} data-moxy={o.moxy} role="img" aria-label={MOXY[o.moxy]} title={MOXY[o.moxy]} />
      {marks.qty > 0 || marks.working > 0 ? <span className={styles.marks}>{marks.qty > 0 ? <b data-kind="held" title={`${String(marks.qty)} held`}>▲{marks.qty}</b> : null}{marks.working > 0 ? <b data-kind="working" title={`${String(marks.working)} working`}>◷{marks.working}</b> : null}</span> : null}
      <button type="button" className={styles.chart} aria-label={`Open the chart of ${o.label}`} title={`Chart ${o.label}`} onClick={() => { onChart(right, row.strike) }}>📈</button>
    </div>
  )
}
