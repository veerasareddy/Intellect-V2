import { useEffect, useState, type ReactNode } from 'react'
import type { DoctorReport, Health, Latency } from '@/contract/types'
import type { TopicEvent } from '@/data/bridge'
import type { DashboardEngine } from '@/data/dashboard'
import { plainWord, written } from '@/shared/decimal'
import { etDateTime } from '@/shared/etTime'
import { scopeText } from '@/shared/stopWords'
import { readingText, stageText } from '../logic/words'
import styles from './Board.module.css'
interface Held<T> { readonly data: T | null; readonly problem: string | null }
const NOTHING = { data: null, problem: null } as const
const next = <T,>(held: Held<T>, event: TopicEvent<T, T>): Held<T> => {
  if (event.kind === 'snapshot' || event.kind === 'delta') return { data: event.data, problem: null }
  if (event.kind === 'stale') return { ...held, problem: 'Changes were missed on the way.' }
  return { ...held, problem: event.kind === 'refused' ? event.refusal.message : event.message }
}
/** Follows `health` and `latency` while the drawer is open. */
function useDiagnostics(engine: DashboardEngine) {
  const [health, setHealth] = useState<Held<Health>>(NOTHING)
  const [latency, setLatency] = useState<Held<Latency>>(NOTHING)
  useEffect(() => {
    const stop = engine.diagnostics({
      health: (event) => { setHealth((held) => next(held, event)) },
      latency: (event) => { setLatency((held) => next(held, event)) },
    })
    return () => { void stop() }
  }, [engine])
  return { health, latency }
}
const micros = (us: number): string => `${written(String(us), 0)} µs`
function Invariants({ health }: { readonly health: Health }) {
  return (
    <table aria-label="Invariants">
      <thead><tr><th>Invariant</th><th>Holds for</th><th>Tier</th><th>Reading</th><th>Target</th><th>Warning</th><th>Critical</th></tr></thead>
      <tbody>
        {health.invariants.map((i) => (
          <tr key={`${i.invariant}:${scopeText(i)}`} data-level={i.reading.level}>
            <td>{plainWord(i.invariant)}</td><td>{scopeText(i)}</td><td>{i.tier}</td><td>{readingText(i.reading)}</td><td>{i.target}</td><td>{i.warning ?? '—'}</td><td>{i.critical}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}
function Feeds({ health }: { readonly health: Health }) {
  return (
    <ul className={styles.lights} aria-label="Feed ages">
      {health.feeds.map((f) => <li key={f.instrument} data-ok="none"><span>{f.instrument}</span><b>{f.age_ms === null ? 'no price yet' : `${written(String(f.age_ms), 0)} ms old`}</b></li>)}
    </ul>
  )
}
function Stages({ latency }: { readonly latency: Latency }) {
  if (latency.stages.length === 0) return <p className={styles.quiet}>Nothing has been measured yet.</p>
  return (
    <table aria-label="Latency per stage">
      <thead><tr><th>Stage</th><th className={styles.num}>Samples</th><th className={styles.num}>p50</th><th className={styles.num}>p95</th><th className={styles.num}>p99</th><th className={styles.num}>p99.9</th></tr></thead>
      <tbody>
        {latency.stages.map((s) => (
          <tr key={`${s.stage}:${s.venue ?? ''}`}>
            <td>{stageText(s)}</td><td className={styles.num}>{s.samples}</td>
            {[s.took.p50_us, s.took.p95_us, s.took.p99_us, s.took.p999_us].map((us, n) => <td key={n} className={styles.num}>{micros(us)}</td>)}
          </tr>
        ))}
      </tbody>
    </table>
  )
}
function Doctor({ report }: { readonly report: DoctorReport | null }) {
  if (report === null) return <p className={styles.quiet}>Doctor has not run since Intellect started.</p>
  return (
    <>
      <p className={styles.quiet}>Ran {etDateTime(report.ran)} ET</p>
      <ul className={styles.lights} aria-label="Doctor">
        {report.checks.map((c) => <li key={c.check} data-ok={c.result === 'PASS' ? true : c.result === 'FAIL' ? false : 'none'}><span>{c.check}</span><b>{c.result}: {c.found}</b></li>)}
      </ul>
    </>
  )
}
function Part<T>({ title, held, children }: { readonly title: string; readonly held: Held<T>; readonly children: (data: T) => ReactNode }) {
  return (
    <section className={styles.part} aria-label={title}>
      <h3>{title}</h3>
      {held.problem === null ? null : <p className={styles.warn} role="status">{held.data === null ? 'Not answered.' : 'This may be old.'} {held.problem}</p>}
      {held.data === null ? (held.problem === null ? <p className={styles.quiet} role="status">Reading…</p> : null) : children(held.data)}
    </section>
  )
}
/** What the engine measures of itself (REQ-UI-014), as its topics `health` and `latency` say it. */
export function Diagnostics({ engine }: { readonly engine: DashboardEngine }) {
  const { health, latency } = useDiagnostics(engine)
  return (
    <div className={styles.diagnostics}>
      <Part title="Invariants" held={health}>{(h) => <Invariants health={h} />}</Part>
      <Part title="Feeds" held={health}>{(h) => <Feeds health={h} />}</Part>
      <Part title="Latency per stage" held={latency}>{(l) => <Stages latency={l} />}</Part>
      <Part title="Doctor" held={health}>{(h) => <Doctor report={h.doctor} />}</Part>
      <section className={styles.part} aria-label="Alert delivery and storage">
        <h3>Alert delivery and storage</h3>
        <p className={styles.quiet}>Intellect does not report these yet.</p>
      </section>
    </div>
  )
}
