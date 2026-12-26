import type { InstrumentReadiness, InstrumentQuote } from '@/contract/types'
import type { InstrumentTab } from '@/data/manual'
import { formatMoney } from '@/shared/money'
import { Stale } from '@/shared/Stale'
import { WAITING } from '@/shared/useFollowed'
import { pctTone, signedPercent } from '../logic/format'
import { SLOW_MS, type Market } from '../useMarket'
import styles from './InstrumentTabs.module.css'

interface TabsProps { readonly instruments: readonly InstrumentTab[]; readonly market: Market; readonly switching: string | null; readonly onSelect: (symbol: string) => void }
const FEED_WORDS: Readonly<Record<InstrumentQuote['quality'], string>> = { LIVE: 'Live', STALE: 'Stale', DOWN: 'Down', WARMING: 'Warming up', RECOVERING: 'Recovering' }

/** The engine's share of a change (0.0026 for +0.26%) as the number the two writers take. */
const percentOf = (share: string | null | undefined): number | null => (share === null || share === undefined ? null : Number(share) * 100)

interface TabProps { readonly i: InstrumentTab; readonly quote: InstrumentQuote | null; readonly problem: string | null; readonly switching: string | null; readonly onSelect: (symbol: string) => void }

const feedOf = (quote: InstrumentQuote | null, problem: string | null): readonly [quality: string, words: string] => {
  if (problem !== null) return ['STALE', problem === WAITING ? WAITING : 'Price feed not answered']
  return quote === null ? ['UNKNOWN', 'Feed unknown'] : [quote.quality, `Feed ${FEED_WORDS[quote.quality]}`]
}

function Tab({ i, quote, problem, switching, onSelect }: TabProps) {
  const change = percentOf(quote?.change_pct)
  const [quality, feed] = feedOf(quote, problem)
  return (
    <button type="button" role="tab" aria-selected={i.selected} className={styles.tab} disabled={switching !== null} data-busy={switching === i.symbol} onClick={() => { onSelect(i.symbol) }}>
      <span className={styles.symbol}>{i.symbol}{i.orders_allowed ? null : <small className={styles.off} title={`Orders on ${i.symbol} are switched off under Config › Instruments & data.`}>orders off</small>}</span>
      <span className={styles.last}>{quote?.last ? formatMoney(Number(quote.last), i.currency) : '—'}</span>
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

/** One tab per tradeable instrument with its price and day change. The tab of the instrument being switched to says so. */
export function InstrumentTabs({ instruments, market, switching, onSelect }: TabsProps) {
  const selected = instruments.find((i) => i.selected)
  return (
    <>
      <div className={styles.tabs} role="tablist" aria-label="Instruments">
        {instruments.map((i) => <Tab key={i.symbol} i={i} quote={market.quoteOf(i.symbol)} problem={market.quoteProblem(i.symbol)} switching={switching} onSelect={onSelect} />)}
        <History readiness={selected ? market.readinessOf(selected.symbol) : null} />
      </div>
      {/* The fill state of the history is from this question; an old one is marked even when it holds nothing back. */}
      <Stale asked={market.readiness} everyMs={SLOW_MS} className={styles.stale} />
    </>
  )
}
