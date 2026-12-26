import { useEffect, useRef } from 'react'
import type { OptionChain } from '@/contract/types'
import type { PositionRow, WorkingOrder } from '@/data/positions'
import { dateWritten, percentWritten, written } from '@/shared/decimal'
import { Panel } from '@/shared/Panel'
import { Stale } from '@/shared/Stale'
import { isOld } from '@/shared/useAsked'
import { useNow } from '@/shared/useNow'
import { ageText } from '../logic/format'
import { ageNow, noChain } from '../logic/market'
import type { EntryKey, Right } from '../logic/ticket'
import { CHAIN_MS, EXPIRIES_MS, type ChainFeed } from '../useMarket'
import { ChainRows } from './ChainRows'
import styles from './ChainPanel.module.css'

interface ChainProps {
  readonly symbol: string
  readonly feed: ChainFeed
  /** Where the figures come from is known: until then none is shown. */
  readonly known: boolean
  /** Why the engine has not said it, when its question failed. */
  readonly sourceProblem: string | null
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

/** How current the chain is: the engine's word and the age of its oldest Greeks, or STALE when the last question was not answered. */
function Health({ feed }: { readonly feed: ChainFeed }) {
  const now = useNow().getTime()
  if (feed.data === null) return null
  // While it is old, one age is enough: the sentence below says how old the figures are.
  if (isOld(feed, CHAIN_MS, now)) return <span className={styles.health} data-health="STALE">STALE</span>
  const age = ageNow(feed.data.greeks_age_ms, feed.at, now)
  return <span className={styles.health} data-health={feed.data.quality}>{feed.data.quality} · Greeks {ageText(age)}</span>
}

/** That no newer list of expiry days has come for a long while: the chain shown may be of the last list. */
function ListOld({ list }: { readonly list: ChainFeed['list'] }) {
  const now = useNow().getTime()
  if (list.data === null || list.problem === null || now - list.at <= EXPIRIES_MS * 3) return null
  return <p className={styles.stale} role="status">The list of expiry days could not be read again.</p>
}

function Meta({ chain, onCentre }: { readonly chain: OptionChain; readonly onCentre: () => void }) {
  const atm = chain.strikes.find((s) => s.strike === chain.atm_strike)
  return (
    <div className={styles.meta}>
      <span>Spot <strong>{written(chain.spot)}</strong></span><span>Expiry <strong>{dateWritten(chain.expiry)}</strong></span><span>ATM IV <strong>C {percentWritten(atm?.call?.iv ?? null)} · P {percentWritten(atm?.put?.iv ?? null)}</strong></span>
      <button type="button" className={styles.centre} onClick={onCentre}>Re-centre</button>
    </div>
  )
}

/** Calls on the left, strikes in the middle, puts on the right. Click a bid or an ask to choose that contract at that price. */
export function ChainPanel(props: ChainProps) {
  const { symbol, feed, strike } = props
  const list = useRef<HTMLDivElement>(null)
  const why = noChain(symbol, feed, props.known, props.sourceProblem)
  const chain = why === null ? feed.data : null
  const shown = chain !== null
  const centre = (): void => { showRow(list.current, '[data-atm="true"]', 'centre') }
  useEffect(centre, [shown])
  useEffect(() => { if (strike !== null) showRow(list.current, `[data-strike="${String(strike)}"]`, 'nearest') }, [strike])
  return (
    <Panel title={`${symbol} option chain`} headerRight={shown ? <Health feed={feed} /> : null} className={styles.panel} bodyClassName={styles.body}>
      {chain === null ? <p className={styles.empty} role={why?.alert ? 'alert' : 'status'}>{why?.text}</p> : (
        <>
          <Meta chain={chain} onCentre={centre} />
          <Stale asked={feed} everyMs={CHAIN_MS} className={styles.stale} />
          <ListOld list={feed.list} />
          <div className={styles.head} aria-hidden="true">
            <span className={styles.callHead}><i>Δ</i><i>Bid</i><i>Ask</i></span><span>Strike</span><span className={styles.putHead}><i>Bid</i><i>Ask</i><i>Δ</i></span>
          </div>
          <div ref={list} className={styles.list} role="grid" aria-label={`${symbol} option chain`}>
            <ChainRows chain={chain} strike={strike} right={props.right} positions={props.positions} orders={props.orders} onLoad={props.onLoad} onChart={props.onChart} />
          </div>
        </>
      )}
    </Panel>
  )
}
