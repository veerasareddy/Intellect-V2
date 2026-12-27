import { useId, useState, type SyntheticEvent } from 'react'
import { connectBroker, type Broker, type BrokerField } from '@/data/settings'
import { isSimulated } from '@/data/source'
import { failureText } from '@/shared/failureText'
import { useCommandLock } from '@/shared/locks'
import { useModal } from '@/shared/useModal'
import styles from './ConnectDialog.module.css'
interface Props { readonly broker: Broker; readonly onClose: () => void; readonly onDone: (text: string) => void }
type Stage = 'form' | 'approving' | 'working' | 'done'
const initial = (b: Broker): Record<string, string> => Object.fromEntries(b.fields.map((f) => [f.key, f.kind === 'choice' ? (f.options?.[0]?.value ?? '') : '']))
function Field({ f, value, invalid, onChange }: { f: BrokerField; value: string; invalid: boolean; onChange: (v: string) => void }) {
  const id = useId()
  return (
    <div className={styles.field}>
      <label htmlFor={id}>{f.label}</label>
      {f.kind === 'choice'
        ? <select id={id} value={value} onChange={(e) => { onChange(e.target.value) }}>{f.options?.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}</select>
        : <input id={id} type={f.kind === 'secret' ? 'password' : 'text'} autoComplete="off" value={value} aria-invalid={invalid} onChange={(e) => { onChange(e.target.value) }} />}
      <small>{f.help}</small>
    </div>
  )
}
/**
 * Connect one broker: only what that broker needs, in plain steps, then Connect. The engine tests the connection and says in words why it
 * refused. Secrets go to the OS keychain, never to a file. Choosing Real money keeps Intellect in simulation until you go live on the Dashboard.
 */
export function ConnectDialog({ broker, onClose, onDone }: Props) {
  const ref = useModal(true)
  const titleId = useId()
  const lock = useCommandLock()
  const [values, setValues] = useState(() => initial(broker))
  const [environment, setEnvironment] = useState<'paper' | 'live'>(broker.environment ?? 'paper')
  const [stage, setStage] = useState<Stage>('form')
  const [problem, setProblem] = useState<{ text: string; field: string | null } | null>(null)
  const [account, setAccount] = useState('')
  const run = (authorized: boolean): void => {
    setStage('working'); setProblem(null)
    void connectBroker(broker.id, environment, values, authorized).then((r) => {
      if (r.ok) { setAccount(r.data.account); setStage('done'); onDone(`${broker.label} is connected (${environment}, account ${r.data.account}).`); return }
      setStage('form')
      const field = r.failure.kind === 'http' && typeof r.failure.evidence?.field === 'string' ? r.failure.evidence.field : null
      setProblem({ text: failureText(r.failure), field })
    })
  }
  const submit = (e: SyntheticEvent): void => { e.preventDefault(); if (broker.sign_in) setStage('approving'); else run(false) }
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onClose() }}>
      <h2 id={titleId} className={styles.title}>Connect {broker.label}</h2>
      {stage === 'done' ? (
        <>
          <p className={styles.ok} role="status">✓ Connected. {environment === 'live' ? 'Real-money' : 'Paper'} account {account}.</p>
          <p className={styles.note}>Intellect can use it now. Choose it as your order broker or price broker under Where orders and prices go.</p>
          <div className={styles.actions}><button type="button" className={styles.submit} onClick={onClose}>Done</button></div>
        </>
      ) : stage === 'approving' ? (
        <>
          <p className={styles.note}>{isSimulated() ? 'This stands in for Schwab’s own page, which opens in your browser.' : 'Approve Intellect on Schwab’s page.'}</p>
          <div className={styles.mockPage} role="group" aria-label="Schwab sign-in">
            <strong>Schwab</strong><span>Allow “Intellect Finance Lab” to see your accounts and place orders?</span>
            <div className={styles.actions}><button type="button" className={styles.cancel} onClick={() => { setStage('form') }}>Deny</button><button type="button" className={styles.submit} {...lock()} onClick={() => { run(true) }}>Approve</button></div>
          </div>
        </>
      ) : (
        <form onSubmit={submit} noValidate>
          <p className={styles.note}>{broker.tagline}</p>
          <ol className={styles.steps}>{broker.steps.map((s) => <li key={s}>{s}</li>)}</ol>
          {broker.fields.map((f) => <Field key={f.key} f={f} value={values[f.key] ?? ''} invalid={problem?.field === f.key} onChange={(v) => { setValues({ ...values, [f.key]: v }); setProblem(null) }} />)}
          <div className={styles.field}>
            <span id={`${titleId}-env`}>Account type</span>
            <div className={styles.seg} role="group" aria-labelledby={`${titleId}-env`}>
              <button type="button" aria-pressed={environment === 'paper'} onClick={() => { setEnvironment('paper') }}>Practice (paper)</button>
              <button type="button" aria-pressed={environment === 'live'} onClick={() => { setEnvironment('live') }}>Real money (live)</button>
            </div>
            {environment === 'live' ? <small className={styles.warn}>Real money. Intellect still starts in simulation and sends nothing real until you go live.</small> : null}
          </div>
          {problem ? <p className={styles.problem} role="alert">{problem.text}</p> : null}
          <div className={styles.actions}>
            <button type="button" className={styles.cancel} onClick={onClose}>Cancel</button>
            <button type="submit" className={styles.submit} {...lock(stage === 'working')}>{stage === 'working' ? 'Connecting…' : broker.sign_in ? 'Sign in with Schwab' : 'Connect'}</button>
          </div>
        </form>
      )}
    </dialog>
  )
}
