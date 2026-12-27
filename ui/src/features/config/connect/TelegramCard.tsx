import { useEffect, useState } from 'react'
import type { Channel } from '@/data/settings'
import { isSimulated } from '@/data/source'
import { useCommandLock } from '@/shared/locks'
import { useChannel } from './useChannel'
import styles from './Cards.module.css'
interface Props { readonly c: Channel; readonly onChanged: (text: string) => void }
type Chan = ReturnType<typeof useChannel>
const clock = (s: number): string => `${String(Math.floor(s / 60))}:${String(s % 60).padStart(2, '0')}`
/** Counts down the seconds the code is still good for, from what the engine last said. */
function useCountdown(from: number | undefined): number {
  const [left, setLeft] = useState(from ?? 0)
  useEffect(() => { setLeft(from ?? 0); if (from === undefined) return; const id = setInterval(() => { setLeft((n) => Math.max(0, n - 1)) }, 1000); return () => { clearInterval(id) } }, [from])
  return left
}
function Waiting({ c, ch }: { c: Channel; ch: Chan }) {
  const left = useCountdown(c.pairing?.seconds_left)
  const lock = useCommandLock()
  if (!c.pairing) return null
  const code = c.pairing.code
  return (
    <>
      <ol className={styles.steps}><li>Press <strong>Open Telegram</strong>.</li><li>Press <strong>Start</strong> in the chat that opens.</li></ol>
      <p className={styles.code} aria-label="Your pairing code">{code}</p>
      <p className={styles.hint}>If Telegram asks, send <code>/start {code}</code> to {c.bot ?? 'the bot'}. Good for {clock(left)}. This card turns green by itself.</p>
      <div className={styles.actions}>
        <a className={styles.primary} href={c.pairing.link} target="_blank" rel="noopener noreferrer">Open Telegram</a>
        <button type="button" className={styles.quiet} {...lock(ch.busy)} onClick={() => { ch.act('unpair', {}, 'Pairing cancelled.') }}>Cancel</button>
      </div>
      {isSimulated() ? <button type="button" className={styles.mock} {...lock(ch.busy)}onClick={() => { ch.act('bind', { code }, 'Telegram is connected to @veera_trader.') }}>Mock: send /start from Telegram</button> : null}
    </>
  )
}
function Paired({ c, ch }: { c: Channel; ch: Chan }) {
  const lock = useCommandLock()
  return (
    <>
      <p className={styles.line}>{c.detail}. Alerts to Telegram are <strong>{c.alerts_on ? 'on' : 'off'}</strong>; change that under Alerts.</p>
      <div className={styles.actions}>
        <button type="button" className={styles.primary} {...lock(ch.busy || !c.can_test)} onClick={ch.test} aria-label="Send a test message to Telegram">Send a test message</button>
        <button type="button" className={styles.quiet} {...lock(ch.busy)}onClick={() => { ch.act('unpair', {}, 'Telegram was disconnected.') }}>Disconnect</button>
      </div>
      {ch.result ? <p className={styles.result} data-ok={ch.result.ok} role={ch.result.ok ? 'status' : 'alert'}>{ch.result.text}</p> : null}
    </>
  )
}
/**
 * Telegram in three taps: press Connect, open Telegram and press Start, and the card turns green by itself. The code is only for the one chat that
 * sends it, and is good for ten minutes. Nothing to install and nothing to copy between apps.
 */
export function TelegramCard({ c, onChanged }: Props) {
  const ch = useChannel('telegram', onChanged)
  const lock = useCommandLock()
  return (
    <article className={styles.card} data-state={c.state} aria-label="Telegram connection">
      <header className={styles.head}><strong>Telegram</strong><span className={styles.state} data-state={c.state}>{c.state_text}</span></header>
      {c.state === 'NOT_CONNECTED' ? (
        <>
          <p className={styles.line}>Get alerts on your phone. It takes three taps and nothing to install.</p>
          <div className={styles.actions}><button type="button" className={styles.primary} {...lock(ch.busy)} onClick={() => { ch.act('start', {}, '') }}>Connect Telegram</button></div>
        </>
      ) : null}
      {c.state === 'PAIRING' ? <Waiting c={c} ch={ch} /> : null}
      {c.state === 'CONNECTED' ? <Paired c={c} ch={ch} /> : null}
      {ch.problem ? <p className={styles.problem} role="alert">{ch.problem}</p> : null}
    </article>
  )
}
