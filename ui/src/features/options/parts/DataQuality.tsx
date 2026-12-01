import type { OptionReadiness } from '@/data/system'
import { Bar } from '@/shared/Bar'
import { etClock } from '@/shared/etTime'
import { Panel } from '@/shared/Panel'
import { useCssVar } from '@/shared/useCssVar'
import type { Feed } from '@/shared/useFeed'
import styles from './Quality.module.css'
const STATE_WORDS: readonly (readonly [keyof OptionReadiness['states'], string])[] = [['COMPLETE', 'Complete'], ['FILLING', 'Filling'], ['GAPPED', 'Gapped'], ['LISTED_LATE', 'Listed late'], ['VENDOR_UNAVAILABLE', 'Vendor unavailable'], ['UNFILLED', 'No bars yet']]
/** Every contract that is not COMPLETE, whatever the reason. */
const notComplete = (r: OptionReadiness): number => Object.values(r.states).reduce((n, c) => n + c, 0) - r.states.COMPLETE
function Ring({ pct, ready, total }: { readonly pct: number; readonly ready: number; readonly total: number }) {
  const ref = useCssVar<HTMLDivElement>('--p', `${String(Math.max(0, Math.min(100, pct)))}%`)
  return <div ref={ref} className={styles.ring} data-ok={pct >= 100} role="img" aria-label={`${String(Math.round(pct))} percent of the fillable strikes are complete, ${String(ready)} of ${String(total)}`}><b>{Math.round(pct)}%</b><small>{ready}/{total}</small></div>
}
function Coverage({ r }: { readonly r: OptionReadiness }) {
  const rows = [
    { label: 'VOG gate', sub: `at least ${String(r.vog_min_bars)} bars`, have: r.strikes_vog_ready },
    { label: 'OSS / Moxy', sub: `at least ${String(r.moxy_warm_bars)} bars`, have: r.strikes_moxy_warm },
    { label: `${String(r.window_sessions)}-session history`, sub: `${String(r.window_bars)} two-minute bars, about ${String(r.window_bars * 2)} minutes`, have: r.strikes_full_history },
  ]
  return (
    <ul className={styles.rows} aria-label="Readiness by use">
      {rows.map((x) => <li key={x.label}><span><b>{x.label}</b><small>{x.sub}</small></span><Bar pct={r.strikes_total === 0 ? 0 : (x.have / r.strikes_total) * 100} tone={x.have === r.strikes_total ? 'good' : 'gold'} /><b>{x.have}/{r.strikes_total}</b></li>)}
    </ul>
  )
}
function Verdict({ r }: { readonly r: OptionReadiness }) {
  const left = r.states.LISTED_LATE + r.states.VENDOR_UNAVAILABLE
  const text = r.ready
    ? `All ${String(r.strikes_total)} fillable strikes are complete: the OSS, the VOG and the Moxy aggregate read them.${left > 0 ? ` ${String(left)} more are named below and left out until they have the history.` : ''}`
    : `${String(r.strikes_total - r.strikes_ready)} of ${String(r.strikes_total)} fillable strikes are not complete yet. Entries on ${r.symbol} wait until ${String(r.gate_pct)}% are, and a check on an incomplete strike is rejected, never passed.`
  return <p className={styles.verdict} data-ok={r.ready} role="status">{text}</p>
}
function Body({ r }: { readonly r: OptionReadiness }) {
  return (
    <div className={styles.body}>
      <Ring pct={r.pct_ready} ready={r.strikes_ready} total={r.strikes_total} />
      <Coverage r={r} />
      <dl className={styles.facts}>
        {STATE_WORDS.map(([key, word]) => <div key={key} data-zero={r.states[key] === 0}><dt>{word}</dt><dd>{r.states[key]}</dd></div>)}
        <div><dt>History from</dt><dd>{r.data_source === 'dxfeed' ? 'DXFeed' : r.data_source}</dd></div>
        <div><dt>Last top-up</dt><dd>{etClock(r.last_topup_at)}</dd></div>
        <div><dt>Next top-up</dt><dd>{etClock(r.next_topup_at)}</dd></div>
      </dl>
      <Verdict r={r} />
      {r.excluded.length === 0 ? null : (
        <details className={styles.left}>
          <summary>Not complete, by name ({r.excluded.length === notComplete(r) ? r.excluded.length : `${String(r.excluded.length)} of ${String(notComplete(r))}`})</summary>
          <ul>{r.excluded.map((x) => <li key={x.contract}><b>{x.contract}</b><span data-state={x.state}>{x.state.replace('_', ' ').toLowerCase()}</span><small>{x.reason}</small></li>)}</ul>
        </details>
      )}
    </div>
  )
}
/** Option data quality: how many strikes of the instrument have the history the OSS, the VOG and the Moxy need (4 checks, 11 §4a), what is left out and why, and where the history comes from. The same figures the Dashboard's readiness strip uses. */
export function DataQuality({ feed }: { readonly feed: Feed<OptionReadiness> }) {
  return (
    <Panel title="Option data quality" className={styles.panel}>
      {feed.state === 'ready' ? <Body r={feed.value} /> : <p className={styles.note} role="status">{feed.state === 'failed' ? 'The option history could not be read.' : 'Reading the option history…'}</p>}
    </Panel>
  )
}
