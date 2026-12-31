import type { PreviewCountKey, PreviewSample, StudioPreviewed } from '@/contract/types'
import { written } from '@/shared/decimal'
import { etDateTime } from '@/shared/etTime'
import { SyntheticMark } from '@/shared/SyntheticMark'
import styles from './Edit.module.css'
const COUNTS: Readonly<Record<PreviewCountKey, string>> = {
  moments: 'Moments judged', passed: 'Every condition true', cooled: 'Held back by its wait', fired: 'Fired', heard: 'Signals heard',
  SIGNAL: 'Signals', ENTRY: 'Would have entered', BYPASSED: 'Entered with the confirm gate passed over', OUTSIDE_WINDOW: 'Outside its windows',
  COOLING: 'In its wait after an entry', ONLY_IF_FAILED: 'Only-if not true', ONLY_IF_SKIPPED: 'Only-if not judged', NO_STRIKE: 'No strike to buy',
  NO_GO_WAIT: 'In the wait after a no-go', NO_GO: 'Confirm said no', INSUFFICIENT_DATA: 'Too little data',
}
/** At most so many moments are listed; the rest are counted. */
const LISTED = 10
function Sample({ sample }: { readonly sample: PreviewSample }) {
  return (
    <li>
      <b>{etDateTime(sample.at)}</b> · {COUNTS[sample.outcome]}
      {sample.contract === null ? null : ` · ${sample.contract}`}
      {sample.premium === null ? null : ` · premium ${written(sample.premium)}`}
      {sample.gates.map((gate) => <span key={gate.name} className={styles.verdict}> {gate.name.replace('_', '-')}: {gate.verdict}{gate.note === null ? '' : ` (${gate.note})`}</span>)}
    </li>
  )
}
/** What the draft would have done on the stored sessions, as the engine's replay says. Nothing was placed or sent. */
export function PreviewResult({ result }: { readonly result: StudioPreviewed }) {
  const listed = result.samples.slice(0, LISTED)
  return (
    <section className={styles.preview} aria-label="Preview result">
      <p className={styles.label}>{result.label}</p>
      <p>
        Replayed over {result.sessions} {result.sessions === 1 ? 'session' : 'sessions'}, {etDateTime(result.from)} to {etDateTime(result.to)}. Nothing was placed or sent.
        {result.synthetic_sessions > 0 ? <> <SyntheticMark /> {result.synthetic_sessions} of them {result.synthetic_sessions === 1 ? 'was' : 'were'} made, not recorded.</> : null}
      </p>
      <dl className={styles.counts}>
        {result.counts.map((one) => <div key={one.key}><dt>{COUNTS[one.key]}</dt><dd>{one.count}</dd></div>)}
      </dl>
      {result.skipped.length === 0 ? null : <p>Not judged: {result.skipped.map((one) => `${one.code} ${String(one.count)}`).join(' · ')}</p>}
      <table className={styles.tally}>
        <caption>Each condition</caption>
        <thead><tr><th scope="col">Condition</th><th scope="col">True</th><th scope="col">False</th><th scope="col">Not judged</th><th scope="col">Not reached</th></tr></thead>
        <tbody>
          {result.conditions.map((one) => (
            <tr key={`${one.gate}:${one.path.join('.')}`}><th scope="row">{one.gate.replace('_', '-')} · {one.type} on {one.on}, {one.frame}</th><td>{one.pass}</td><td>{one.fail}</td><td>{one.skip}</td><td>{one.not_evaluated}</td></tr>
          ))}
        </tbody>
      </table>
      {listed.length === 0 ? <p>No moment to show.</p> : <ol className={styles.samples} aria-label="Moments">{listed.map((sample, i) => <Sample key={i} sample={sample} />)}</ol>}
      {result.samples_total > listed.length ? <p>{result.samples_total - listed.length} more moments are not listed.</p> : null}
      {result.notes.map((note) => <p key={note} className={styles.hint}>{note}</p>)}
    </section>
  )
}
