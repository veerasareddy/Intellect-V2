import { useState } from 'react'
import { Eye, EyeOff, FlaskConical, Link2, LockKeyhole, UserRound, Zap } from 'lucide-react'
import { Btn } from '../dna/components'
import { useUi } from './store'

/** Owner login (REQ-UI-010). Mock: any credentials; nothing is stored except the session name. */
export function Login() {
  const login = useUi((s) => s.login)
  const [u, setU] = useState('veera')
  const [p, setP] = useState('')
  const [show, setShow] = useState(false)
  const [env, setEnv] = useState<'paper' | 'live'>('paper')
  const now = new Date(Date.UTC(2026, 10, 12, 15, 41)).toLocaleTimeString('en-US', { timeZone: 'America/New_York', hour: '2-digit', minute: '2-digit' })
  return (
    <div className="login-wrap">
      <div className="login-glow" aria-hidden="true" />
      <div className="col" style={{ alignItems: 'center', gap: 0, position: 'relative', zIndex: 1 }}>
        <span className="brand-bars lg" style={{ filter: 'drop-shadow(0 0 18px rgba(74,222,128,0.35))' }}><i className="g" /><i className="r" /></span>
        <div className="wordmark" style={{ fontSize: 46, marginTop: 16, lineHeight: 1 }}>INTELLECT</div>
        <div className="mono" style={{ color: 'var(--gold)', letterSpacing: 9, fontSize: 12, fontWeight: 700, marginTop: 10 }}>FINANCE LAB</div>
        <div className="login-status">
          <span style={{ color: 'var(--green)' }}><span className="dot" /> MARKET OPEN</span><span className="sep" /><span>{now} ET</span><span className="sep" /><span style={{ color: 'var(--gold)' }}><Link2 size={12} /> LOCAL ENGINE</span>
        </div>
        <form className="login-card" onSubmit={(e) => { e.preventDefault(); if (u.trim()) login(u.trim()) }} aria-label="Sign in">
          <div className="center"><span className="chip gold" style={{ letterSpacing: 2.5 }}>SECURE ACCESS</span></div>
          <div className="center muted" style={{ marginBottom: 6 }}>Sign in to your trading terminal</div>
          <label className="col" style={{ gap: 6 }}><span className="label"><UserRound size={11} style={{ verticalAlign: -1 }} /> Username</span><input className="input" value={u} onChange={(e) => setU(e.target.value)} autoFocus data-testid="login-user" /></label>
          <label className="col" style={{ gap: 6 }}><span className="label"><LockKeyhole size={11} style={{ verticalAlign: -1 }} /> Password</span>
            <span className="row" style={{ position: 'relative' }}><input className="input grow" type={show ? 'text' : 'password'} value={p} onChange={(e) => setP(e.target.value)} data-testid="login-pass" placeholder="mock — any value" style={{ paddingRight: 36 }} />
              <button type="button" className="btn sm icon" style={{ position: 'absolute', right: 6, border: 'none', background: 'transparent' }} onClick={() => setShow((x) => !x)} aria-label={show ? 'Hide password' : 'Show password'}>{show ? <EyeOff size={14} /> : <Eye size={14} />}</button></span>
          </label>
          <div className="label" style={{ marginTop: 6 }}>Environment</div>
          <div className="grid" style={{ gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            {(['paper', 'live'] as const).map((e) => (
              <button key={e} type="button" className={`env-card ${env === e ? 'on' : ''} ${e}`} onClick={() => setEnv(e)} aria-pressed={env === e}>
                <span className="env-dot"><span className="dot" />{e === 'paper' ? 'Broker ready' : 'Not connected'}</span>
                {e === 'paper' ? <FlaskConical size={20} /> : <Zap size={20} />}
                <b>{e.toUpperCase()}</b>
                <span className="dim" style={{ fontSize: 11 }}>{e === 'paper' ? 'Virtual money' : 'Real capital'}</span>
              </button>
            ))}
          </div>
          <Btn type="submit" tone="primary" size="lg" testId="login-submit">SIGN IN</Btn>
          <div className="dim center" style={{ fontSize: 11 }}>One owner per install · runs on this machine only</div>
        </form>
        <div className="mono dim" style={{ marginTop: 22, letterSpacing: 4, fontSize: 10.5 }}>ELITE ALGORITHMIC TRADING · V2 PROTOTYPE</div>
      </div>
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
