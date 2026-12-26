import type { ReactNode } from 'react'
import type { HistoryReadiness, InstrumentReadiness } from '@/contract/types'
import { Stale } from '@/shared/Stale'
import type { Asked } from '@/shared/useAsked'
import { READINESS_MS } from '../useOptions'
import { Bar } from '@/shared/Bar'
import { percentDown, plainWord } from '@/shared/decimal'
import { etClock } from '@/shared/etTime'
import { Panel } from '@/shared/Panel'
import { useCssVar } from '@/shared/useCssVar'
import styles from './Quality.module.css'

type Named = 'filling' | 'gapped' | 'listed_late' | 'vendor_unavailable' | 'unfilled'
const STATES: readonly (readonly [Named, string])[] = [['filling', 'Filling'], ['gapped', 'Gapped'], ['listed_late', 'Listed late'], ['vendor_unavailable', 'Vendor unavailable'], ['unfilled', 'No bars yet']]
const SOURCES = { tastytrade: 'DXFeed, through tastytrade', ibkr: 'Interactive Brokers', synthetic: 'Invented sample data' } as const

function Ring({ r }: { readonly r: InstrumentReadiness }) {
  const share = r.ready_pct === null ? null : percentDown(r.ready_pct)
  const ref = useCssVar<HTMLDivElement>('--p', `${String(share === null ? 0 : Math.max(0, Math.min(100, Number(r.ready_pct) * 100)))}%`)
  const full = r.ready_pct !== null && Number(r.ready_pct) >= 1
  return (
    <div ref={ref} className={styles.ring} data-ok={full} role="img" aria-label={share === null ? 'No contracts to judge yet' : `${share} of the fillable contracts are complete, ${String(r.complete)} of ${String(r.fillable)}`}>
      <b>{share ?? '—'}</b><small>{r.complete}/{r.fillable}</small>
    </div>
  )
}

function Coverage({ r }: { readonly r: InstrumentReadiness }) {
  const rows = [
    { label: 'VOG gate', sub: `at least ${String(r.vog_min_bars)} bars`, have: r.vog_ready },
    { label: 'OSS / Moxy', sub: `at least ${String(r.moxy_min_bars)} bars`, have: r.moxy_ready },
    { label: `${String(r.window_sessions)}-session history`, sub: `every bar of the last ${String(r.window_sessions)} sessions`, have: r.full_history },
  ]
  return (
    <ul className={styles.rows} aria-label="Readiness by use">
      {rows.map((x) => <li key={x.label}><span><b>{x.label}</b><small>{x.sub}</small></span><Bar pct={r.fillable === 0 ? 0 : (x.have / r.fillable) * 100} tone={r.fillable > 0 && x.have === r.fillable ? 'good' : 'gold'} /><b>{x.have}/{r.fillable}</b></li>)}
    </ul>
  )
}

const topup = (r: InstrumentReadiness, at: string | null): string => {
  if (at !== null) return etClock(at)
  return r.source === 'synthetic' ? '— (invented data is not topped up)' : '— (not yet)'
}

function Verdict({ r }: { readonly r: InstrumentReadiness }) {
  const text = r.fillable === 0
    ? `No ${r.symbol} options are loaded right now, so there is no history to check.`
    : r.entries_open
      ? `The history of ${r.symbol} is enough: it does not hold back new entries. ${String(r.complete)} of ${String(r.fillable)} contracts are complete.`
      : `New entries on ${r.symbol} wait until ${percentDown(r.gate_pct)} of the contracts are complete. ${String(r.complete)} of ${String(r.fillable)} are now.`
  return <p className={styles.verdict} data-ok={r.entries_open} role="status">{text}</p>
}

function Named({ r }: { readonly r: InstrumentReadiness }) {
  const rows = [
    ...STATES.flatMap(([key, word]) => r[key].map((contract) => ({ contract, word: plainWord(word) }))),
    // Quiet stretches are shown (ADR-0052 item 8); such a contract can be complete.
    ...r.quiet.map((q) => ({ contract: q.contract_id, word: `Quiet from ${etClock(q.from)} to ${etClock(q.to)}` })),
  ]
  if (rows.length === 0) return null
  return (
    <details className={styles.left}>
      <summary>Not complete or quiet, by name ({rows.length})</summary>
      <ul>{rows.map((x) => <li key={`${x.contract} ${x.word}`}><b>{x.contract}</b><span>{x.word}</span><small>{x.contract === r.oldest_incomplete ? 'the oldest one' : ''}</small></li>)}</ul>
    </details>
  )
}

function Body({ r }: { readonly r: InstrumentReadiness }) {
  return (
    <div className={styles.body}>
      <Ring r={r} />
      <Coverage r={r} />
      <dl className={styles.facts}>
        <div data-zero={r.complete === 0}><dt>Complete</dt><dd>{r.complete}</dd></div>
        {STATES.map(([key, word]) => <div key={key} data-zero={r[key].length === 0}><dt>{word}</dt><dd>{r[key].length}</dd></div>)}
        <div><dt>History from</dt><dd>{r.source === null ? '—' : SOURCES[r.source]}</dd></div>
        <div><dt>Last top-up</dt><dd>{topup(r, r.last_topup)}</dd></div>
        <div><dt>Next top-up</dt><dd>{topup(r, r.next_topup)}</dd></div>
      </dl>
      <Verdict r={r} />
      <Named r={r} />
    </div>
  )
}

interface Props {
  readonly readiness: Asked<HistoryReadiness>
  readonly symbol: string
  readonly mark: ReactNode
}

/** Option data quality: how many contracts of the instrument have the history the gates need (11 §4a), what is left out and why, and where the history comes from. The same figures the Dashboard's readiness strip uses. */
export function DataQuality({ readiness, symbol, mark }: Props) {
  const r = readiness.data?.instruments.find((i) => i.symbol === symbol) ?? null
  return (
    <Panel title="Option data quality" className={styles.panel} headerRight={mark}>
      <Stale asked={readiness} everyMs={READINESS_MS} className={styles.note} />
      {r === null ? <p className={styles.note} role="status">{readiness.problem === null ? 'Reading the option history…' : 'The option history could not be read.'}</p> : <Body r={r} />}
    </Panel>
  )
}
