import { useState } from 'react'
import type { Channel } from '@/data/settings'
import { isSimulated } from '@/data/source'
import { useCommandLock } from '@/shared/locks'
import { useChannel } from './useChannel'
import styles from './Cards.module.css'
interface Props { readonly c: Channel; readonly onChanged: (text: string) => void }
type Chan = ReturnType<typeof useChannel>
function Address({ ch, onCode }: { ch: Chan; onCode: (code: string) => void }) {
  const [address, setAddress] = useState('')
  const lock = useCommandLock()
  return (
    <form className={styles.form} onSubmit={(e) => { e.preventDefault(); ch.act('start', { address }, 'A code was sent.', (d) => { onCode(d.code ?? '') }) }}>
      <p className={styles.line}>Get alerts in your inbox. We send a code to check it is yours.</p>
      <input className={styles.input} type="email" autoComplete="email" aria-label="Email address" placeholder="you@example.com" value={address} onChange={(e) => { setAddress(e.target.value) }} />
      <div className={styles.actions}><button type="submit" className={styles.primary} {...lock(ch.busy || address.trim() === '', address.trim() === '' ? 'Type your email address first.' : undefined)}>Send me a code</button></div>
    </form>
  )
}
function Code({ c, ch, shown }: { c: Channel; ch: Chan; shown: string | null }) {
  const [code, setCode] = useState('')
  const lock = useCommandLock()
  return (
    <form className={styles.form} onSubmit={(e) => { e.preventDefault(); ch.act('verify', { code }, 'Email is connected.') }}>
      <p className={styles.line}>{c.detail}. Type the six digits.</p>
      <input className={styles.input} inputMode="numeric" autoComplete="one-time-code" maxLength={6} aria-label="Six-digit code" placeholder="123456" value={code} onChange={(e) => { setCode(e.target.value.replace(/\D/g, '')) }} />
      {isSimulated() && shown !== null ? <p className={styles.mockHint}>Mock: your code is {shown}</p> : null}
      <div className={styles.actions}>
        <button type="submit" className={styles.primary} {...lock(ch.busy || code.length !== 6, code.length !== 6 ? 'Type the six digits first.' : undefined)}>Verify</button>
        <button type="button" className={styles.quiet} {...lock(ch.busy)}onClick={() => { ch.act('remove', {}, 'Email setup was cancelled.') }}>Use another address</button>
      </div>
    </form>
  )
}
function Verified({ c, ch }: { c: Channel; ch: Chan }) {
  const lock = useCommandLock()
  return (
    <>
      <p className={styles.line}>{c.detail}. Alerts to email are <strong>{c.alerts_on ? 'on' : 'off'}</strong>; change that under Alerts.</p>
      <div className={styles.actions}>
        <button type="button" className={styles.primary} {...lock(ch.busy || !c.can_test)} onClick={ch.test} aria-label="Send a test message to email">Send a test message</button>
        <button type="button" className={styles.quiet} {...lock(ch.busy)}onClick={() => { ch.act('remove', {}, 'Email was removed.') }}>Remove</button>
      </div>
      {ch.result ? <p className={styles.result} data-ok={ch.result.ok} role={ch.result.ok ? 'status' : 'alert'}>{ch.result.text}</p> : null}
    </>
  )
}
/** Email in two steps: type the address, then type the six-digit code that arrives. The address only receives alerts once it is verified. */
export function EmailCard({ c, onChanged }: Props) {
  const ch = useChannel('email', onChanged)
  const [shown, setShown] = useState<string | null>(null)
  return (
    <article className={styles.card} data-state={c.state} aria-label="Email connection">
      <header className={styles.head}><strong>Email</strong><span className={styles.state} data-state={c.state}>{c.state_text}</span></header>
      {c.state === 'NOT_CONNECTED' ? <Address ch={ch} onCode={setShown} /> : null}
      {c.state === 'PAIRING' ? <Code c={c} ch={ch} shown={shown} /> : null}
      {c.state === 'CONNECTED' ? <Verified c={c} ch={ch} /> : null}
      {ch.problem ? <p className={styles.problem} role="alert">{ch.problem}</p> : null}
    </article>
  )
}
