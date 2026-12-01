import { useEffect, useRef } from 'react'
import type { Manual } from '@/data/manual'
import type { PositionRow, WorkingOrder } from '@/data/positions'
import { Panel } from '@/shared/Panel'
import { ageText } from '../logic/format'
import type { EntryKey, Right } from '../logic/ticket'
import { ChainRows } from './ChainRows'
import styles from './ChainPanel.module.css'
interface ChainProps {
  readonly data: Manual
  readonly strike: number | null
  readonly right: Right
  readonly positions: readonly PositionRow[]
  readonly orders: readonly WorkingOrder[]
  readonly onLoad: (right: Right, strike: number, entry?: EntryKey) => void
  readonly onChart: (right: Right, strike: number) => void
}
/** Scrolls the chain list, and only the list, so a row is in view. The page itself never moves. */
function showRow(list: HTMLElement | null, selector: string, where: 'centre' | 'nearest'): void {
  const row = list?.querySelector<HTMLElement>(selector)
  if (!list || !row) return
  const top = row.offsetTop - list.offsetTop
  if (where === 'centre') list.scrollTop = top - (list.clientHeight - row.clientHeight) / 2
  else if (top < list.scrollTop) list.scrollTop = top
  else if (top + row.clientHeight > list.scrollTop + list.clientHeight) list.scrollTop = top + row.clientHeight - list.clientHeight
}
/** Calls on the left, strikes in the middle, puts on the right. Click a bid or an ask to load that contract at that price. */
export function ChainPanel(props: ChainProps) {
  const { data, strike } = props
  const list = useRef<HTMLDivElement>(null)
  const chain = data.chain
  const centre = (): void => { showRow(list.current, '[data-atm="true"]', 'centre') }
  useEffect(centre, [data.symbol])
  useEffect(() => { if (strike !== null) showRow(list.current, `[data-strike="${String(strike)}"]`, 'nearest') }, [strike])
  return (
    <Panel title={`${data.symbol} option chain`} headerRight={chain ? <span className={styles.health} data-health={chain.health}>{chain.health} · {ageText(chain.max_greeks_age_ms)}</span> : null} className={styles.panel} bodyClassName={styles.body}>
      {chain === null ? <p className={styles.empty}>{data.symbol} has no option chain to trade.</p> : (
        <>
          <div className={styles.meta}>
            <span>Spot <strong>{chain.spot.toFixed(2)}</strong></span><span>Expiry <strong>{chain.expiry}</strong></span><span>ATM IV <strong>C {chain.atm_iv.call.toFixed(1)}% · P {chain.atm_iv.put.toFixed(1)}%</strong></span>
            <button type="button" className={styles.centre} onClick={centre}>Re-centre</button>
          </div>
          <div className={styles.head} aria-hidden="true">
            <span className={styles.callHead}><i>Δ</i><i>Bid</i><i>Ask</i></span><span>Strike</span><span className={styles.putHead}><i>Bid</i><i>Ask</i><i>Δ</i></span>
          </div>
          <div ref={list} className={styles.list} role="grid" aria-label={`${data.symbol} option chain`}>
            <ChainRows rows={chain.rows} spot={chain.spot} strike={strike} right={props.right} positions={props.positions} orders={props.orders} onLoad={props.onLoad} onChart={props.onChart} />
          </div>
        </>
      )}
    </Panel>
  )
}
