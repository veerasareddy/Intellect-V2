import type { InstrumentReadiness, InstrumentQuote } from '@/contract/types'
import { written } from '@/shared/decimal'
import { Stale } from '@/shared/Stale'
import { WAITING } from '@/shared/useFollowed'
import { pctTone, signedPercent } from '../logic/format'
import { TRADED } from '../logic/market'
import { SLOW_MS, type Market } from '../useMarket'
import styles from './InstrumentTabs.module.css'

interface TabsProps { readonly selected: string; readonly market: Market; readonly onSelect: (symbol: string) => void }
const FEED_WORDS: Readonly<Record<InstrumentQuote['quality'], string>> = { LIVE: 'Live', STALE: 'Stale', DOWN: 'Down', WARMING: 'Warming up', RECOVERING: 'Recovering' }

/** The engine's share of a change (0.0026 for +0.26%) as the number the two writers take. */
const percentOf = (share: string | null | undefined): number | null => (share === null || share === undefined ? null : Number(share) * 100)

interface TabProps { readonly symbol: string; readonly selected: boolean; readonly quote: InstrumentQuote | null; readonly problem: string | null; readonly onSelect: (symbol: string) => void }

const feedOf = (quote: InstrumentQuote | null, problem: string | null): readonly [quality: string, words: string] => {
  if (problem !== null) return ['STALE', problem === WAITING ? WAITING : 'Price feed not answered']
  return quote === null ? ['UNKNOWN', 'Feed unknown'] : [quote.quality, `Feed ${FEED_WORDS[quote.quality]}`]
}

function Tab({ symbol, selected, quote, problem, onSelect }: TabProps) {
  const change = percentOf(quote?.change_pct)
  const [quality, feed] = feedOf(quote, problem)
  return (
    <button type="button" role="tab" aria-selected={selected} className={styles.tab} onClick={() => { onSelect(symbol) }}>
      <span className={styles.symbol}>{symbol}</span>
      <span className={styles.last}>{written(quote?.last ?? null)}</span>
      <span className={styles.change} data-tone={pctTone(change)}>{signedPercent(change)}</span>
      <span className={styles.feed} data-quality={quality} role="img" aria-label={feed} title={feed} />
    </button>
  )
}

/** What holds new entries of the instrument on screen back, as far as its option history goes. */
function History({ readiness }: { readonly readiness: InstrumentReadiness | null }) {
  if (readiness === null || readiness.entries_open) return null
  const { symbol, complete, fillable } = readiness
  // The whole reason is written out (REQ-UI-053): what holds, and what waits for it.
  const text = fillable > 0 ? `History: ${String(complete)} of ${String(fillable)} contracts complete. New ${symbol} entries wait for the rest.` : `No ${symbol} options are loaded right now. New ${symbol} entries wait for them.`
  return <span className={styles.history} role="status">{text}</span>
}

/** One tab per tradeable instrument with its price and day change. Choosing one changes what is on screen, nothing in the engine. */
export function InstrumentTabs({ selected, market, onSelect }: TabsProps) {
  return (
    <>
      <div className={styles.tabs} role="tablist" aria-label="Instruments">
        {TRADED.map((symbol) => <Tab key={symbol} symbol={symbol} selected={symbol === selected} quote={market.quoteOf(symbol)} problem={market.quoteProblem(symbol)} onSelect={onSelect} />)}
        <History readiness={market.readinessOf(selected)} />
      </div>
      {/* The fill state of the history is from this question; an old one is marked even when it holds nothing back. */}
      <Stale asked={market.readiness} everyMs={SLOW_MS} className={styles.stale} />
    </>
  )
}
