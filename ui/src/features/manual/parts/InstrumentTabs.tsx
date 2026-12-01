import type { InstrumentTab } from '@/data/manual'
import { formatMoney } from '@/shared/money'
import { pctTone, signedPercent } from '../logic/format'
import styles from './InstrumentTabs.module.css'
interface TabsProps { readonly instruments: readonly InstrumentTab[]; readonly switching: string | null; readonly history: { readonly ready: number; readonly total: number; readonly reason: string | null }; readonly onSelect: (symbol: string) => void }
const FEED_WORDS: Readonly<Record<string, string>> = { LIVE: 'Live', STALE: 'Stale', DOWN: 'Down', WARMING: 'Warming up', RECOVERING: 'Recovering' }
/** One tab per tradeable instrument with its price and day change. The tab of the instrument being switched to says so. */
export function InstrumentTabs({ instruments, switching, history, onSelect }: TabsProps) {
  return (
    <div className={styles.tabs} role="tablist" aria-label="Instruments">
      {instruments.map((i) => (
        <button key={i.symbol} type="button" role="tab" aria-selected={i.selected} className={styles.tab} disabled={switching !== null} data-busy={switching === i.symbol} onClick={() => { onSelect(i.symbol) }}>
          <span className={styles.symbol}>{i.symbol}{i.orders_allowed ? null : <small className={styles.off} title={`Orders on ${i.symbol} are switched off under Config › Instruments & data.`}>orders off</small>}</span>
          <span className={styles.last}>{i.last === null ? '—' : formatMoney(i.last, i.currency)}</span>
          <span className={styles.change} data-tone={pctTone(i.change_pct)}>{signedPercent(i.change_pct)}</span>
          <span className={styles.feed} data-quality={i.quality} role="img" aria-label={`Feed ${FEED_WORDS[i.quality] ?? i.quality}`} title={`Feed ${FEED_WORDS[i.quality] ?? i.quality}`} />
        </button>
      ))}
      {history.reason ? <span className={styles.history} role="status" title={history.reason}>History {history.ready}/{history.total} filling</span> : null}
    </div>
  )
}
