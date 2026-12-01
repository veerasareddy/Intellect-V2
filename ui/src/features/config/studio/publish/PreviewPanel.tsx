import type { Catalogue } from '@/data/studio'
import type { Preview, PreviewSample, PreviewTally } from '@/data/studioPublish'
import { etDateTime } from '@/shared/etTime'
import { conditionText, funnel, gateText, headline, OUTCOME_TEXT, share, skipText } from './logic/previewText'
import styles from './Preview.module.css'
interface Props { readonly preview: Preview; readonly catalogue: Catalogue; readonly current: boolean }
const RESULT_TEXT = { PASS: 'passed', FAIL: 'failed', SKIP: 'could not be judged', NOT_EVALUATED: 'not reached' } as const
function Conditions({ rows, catalogue }: { rows: readonly PreviewTally[]; catalogue: Catalogue }) {
  const labelOf = (type: string): string => catalogue.rules.find((r) => r.type === type)?.label ?? type
  return (
    <table className={styles.table} aria-label="How each condition fared">
      <thead><tr><th>Condition</th><th>Passed</th><th>Failed</th><th>Could not be judged</th></tr></thead>
      <tbody>
        {rows.map((t) => {
          const total = t.pass + t.fail + t.skip
          return <tr key={`${t.gate}:${t.path.join('.')}`}><td><small>{gateText(t.gate)}</small> {conditionText(t, labelOf, catalogue.strike_source)}</td><td>{t.pass} <small>{share(t.pass, total)}</small></td><td>{t.fail}</td><td>{t.skip}</td></tr>
        })}
      </tbody>
    </table>
  )
}
function Sample({ s, catalogue }: { s: PreviewSample; catalogue: Catalogue }) {
  const labelOf = (type: string): string => catalogue.rules.find((r) => r.type === type)?.label ?? type
  return (
    <li>
      <details>
        <summary>
          <b>{etDateTime(s.at)}</b> <span data-outcome={s.outcome}>{OUTCOME_TEXT[s.outcome]}</span>
          {s.scanner === '' ? null : <span> · from {s.scanner}</span>}
          {s.contract === null ? null : <span> · {s.contract}{s.premium === null ? '' : ` at ${s.premium.toFixed(2)}`}</span>}
        </summary>
        {s.gates.map((g) => (
          <div key={g.name} className={styles.gate}>
            <p><b>{gateText(g.name)}</b>: {RESULT_TEXT[g.verdict]}{g.note === undefined ? '' : ` (${g.note})`}</p>
            <ul>{g.recorded.map((r) => <li key={r.path.join('.')} data-result={r.result}>{labelOf(r.type)} · {r.on === catalogue.strike_source ? 'the option strike' : r.on} · {r.frame}: {RESULT_TEXT[r.result]}{r.reason === undefined ? '' : `. ${skipText(r.reason.split(':')[0] ?? '')}`}</li>)}</ul>
          </div>
        ))}
      </details>
    </li>
  )
}
/** What the engine says the draft would have done on the recorded bars: how many times, the steps it went through, which conditions held it back, and each time it acted. */
export function PreviewPanel({ preview, catalogue, current }: Props) {
  const lines = funnel(preview)
  return (
    <section className={styles.panel} aria-label="Preview">
      <header>
        <h4>Preview</h4>
        <span className={styles.simulated}>SIMULATED</span>
        {current ? <span className={styles.fresh}>Of this draft</span> : <span className={styles.stale} role="status">Out of date: the draft changed since</span>}
      </header>
      <p className={styles.headline}>{headline(preview)}</p>
      <p className={styles.small}>{preview.label}, from {etDateTime(preview.from)} to {etDateTime(preview.to)}. Nothing was placed or sent.</p>
      <ul className={styles.funnel} aria-label="Steps it went through">{lines.map((l) => <li key={l.key}><b>{l.count}</b> {l.text}</li>)}</ul>
      {preview.skipped.length === 0 ? null : (
        <div className={styles.skipped} aria-label="What could not be judged">
          <h5>What could not be judged</h5>
          <ul>{preview.skipped.map((s) => <li key={s.code}><b>{s.count}</b> · {skipText(s.code)}</li>)}</ul>
        </div>
      )}
      {preview.conditions.length === 0 ? null : <Conditions rows={preview.conditions} catalogue={catalogue} />}
      {preview.samples.length === 0 ? null : (
        <div>
          <h5>{preview.kind === 'SCANNER' ? 'Each time it fired' : 'Entries first, then the signals it turned away'}{preview.samples_total > preview.samples.length ? ` (first ${String(preview.samples.length)} of ${String(preview.samples_total)})` : ''}</h5>
          <ol className={styles.samples}>{preview.samples.map((s) => <Sample key={`${s.at}:${s.scanner}:${s.contract ?? ''}`} s={s} catalogue={catalogue} />)}</ol>
        </div>
      )}
      {preview.notes.map((n) => <p key={n} className={styles.small}>{n}</p>)}
    </section>
  )
}
