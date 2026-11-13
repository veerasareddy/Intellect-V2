import { useState } from 'react'
import { Btn } from '../dna/components'
import { useUi } from './store'

/** Owner login (REQ-UI-026). Mock: any credentials; nothing is stored except the session name. */
export function Login() {
  const login = useUi((s) => s.login)
  const [u, setU] = useState('veera')
  const [p, setP] = useState('')
  return (
    <div className="login-wrap">
      <form className="login-card" onSubmit={(e) => { e.preventDefault(); if (u.trim()) login(u.trim()) }} aria-label="Sign in">
        <div className="row" style={{ justifyContent: 'center', marginBottom: 10 }}>
          <span className="brand-bars lg"><i className="g" /><i className="r" /></span>
        </div>
        <div className="center"><div className="brand-name" style={{ fontSize: 16, letterSpacing: 5 }}>INTELLECT</div><div className="brand-sub">FINANCE LAB · V2</div></div>
        <div className="label" style={{ marginTop: 18 }}>Secure access · owner</div>
        <label className="col" style={{ marginTop: 10, gap: 3 }}><span className="label">Username</span><input className="input" value={u} onChange={(e) => setU(e.target.value)} autoFocus data-testid="login-user" /></label>
        <label className="col" style={{ marginTop: 8, gap: 3 }}><span className="label">Password</span><input className="input" type="password" value={p} onChange={(e) => setP(e.target.value)} data-testid="login-pass" placeholder="mock — any value" /></label>
        <Btn type="submit" tone="primary" size="lg" testId="login-submit">Sign in</Btn>
        <div className="dim center" style={{ fontSize: 10, marginTop: 6 }}>Phase 1 prototype · local mock engine · no network</div>
      </form>
    </div>
  )
}

const STEPS = ['Owner', 'Mode', 'Brokers', 'Alerts', 'Starter pack', 'Done'] as const

/** First-run wizard (REQ-REL-005, REQ-UI-026). Mock only: choices are shown, not persisted. */
export function FirstRun() {
  const done = useUi((s) => s.finishFirstRun)
  const [i, setI] = useState(0)
  const [brokers, setBrokers] = useState<Record<string, boolean>>({ IBKR: true, Tastytrade: true, Schwab: false, Tradier: false })
  const step = STEPS[i]!
  return (
    <div className="backdrop">
      <div className="modal" role="dialog" aria-label="First run setup" style={{ width: 560 }} data-testid="first-run">
        <div className="modal-title">Welcome to Intellect V2 · {i + 1}/{STEPS.length} {step}</div>
        <div className="row" style={{ marginBottom: 12 }}>{STEPS.map((s, k) => <span key={s} className={`badge ${k <= i ? 'gold' : 'dim'}`}>{s}</span>)}</div>
        <div style={{ minHeight: 130, lineHeight: 1.6 }} className="muted">
          {step === 'Owner' && <>This install has one owner. Password hashed with Argon2id; optional TOTP. Nothing ships with other users' data.</>}
          {step === 'Mode' && <>Environment: <b className="gold">PAPER</b>. Live Dry Run: <b className="amber">ON</b> by default. You can change both later in Config → Mode.</>}
          {step === 'Brokers' && (<div className="col">{Object.keys(brokers).map((b) => <label key={b} className="row"><input type="checkbox" checked={brokers[b]} onChange={(e) => setBrokers({ ...brokers, [b]: e.target.checked })} /> {b} <span className="dim">(credentials go to the OS keychain — mock)</span></label>)}</div>)}
          {step === 'Alerts' && <>Pair Telegram with a one-time token and verify email (Config → Alerts). Mock: nothing is sent.</>}
          {step === 'Starter pack' && <>Import the signed starter content pack: instrument registry (SPX, SPY, ES, NQ, QQQ, IWM, VIX), OSS and VOG templates, two strategy lanes, five wealth ladders. Imports arrive as drafts.</>}
          {step === 'Done' && <>Ready. The prototype opens on the Health page with a simulated SPX morning session.</>}
        </div>
        <div className="row" style={{ justifyContent: 'space-between', marginTop: 10 }}>
          <Btn onClick={() => setI(Math.max(0, i - 1))} disabled={i === 0}>Back</Btn>
          {i < STEPS.length - 1 ? <Btn tone="primary" onClick={() => setI(i + 1)} testId="first-run-next">Next</Btn> : <Btn tone="primary" onClick={done} testId="first-run-done">Open Intellect</Btn>}
        </div>
      </div>
    </div>
  )
}
