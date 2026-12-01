import { useState } from 'react'
import { disconnectBroker, type Broker } from '@/data/settings'
import { ConfirmDialog } from '@/shared/ConfirmDialog'
import { failureText } from '@/shared/failureText'
import { BrokerCard } from './BrokerCard'
import { ConnectDialog } from './ConnectDialog'
import { EmailCard } from './EmailCard'
import { TelegramCard } from './TelegramCard'
import { useConnections } from './useConnections'
import styles from './Connections.module.css'
interface Props { readonly onNotice: (kind: 'ok' | 'error', text: string) => void }
/**
 * Connect your four brokers, Telegram and email, each from its own card with one button. The cards say what is connected, to which account,
 * and what it serves. Everything the owner types here is checked by the engine and kept in the OS keychain.
 */
export function Connections({ onNotice }: Props) {
  const { feed, reload } = useConnections()
  const [connecting, setConnecting] = useState<Broker | null>(null)
  const [leaving, setLeaving] = useState<Broker | null>(null)
  const [busy, setBusy] = useState(false)
  if (feed.state === 'loading') return <p className={styles.note} role="status">Loading your connections…</p>
  if (feed.state === 'failed') return <p className={styles.problem} role="alert">Your connections could not be loaded.</p>
  const { brokers, channels } = feed.value
  const disconnect = (): void => {
    if (!leaving) return
    const b = leaving
    setBusy(true)
    void disconnectBroker(b.id).then((r) => { setBusy(false); setLeaving(null); if (r.ok) { onNotice('ok', `${b.label} was disconnected. Its history stays.`); reload() } else onNotice('error', `Disconnect ${b.label}: ${failureText(r.failure)}`) })
  }
  const changed = (text: string): void => { if (text !== '') onNotice('ok', text); reload() }
  return (
    <div className={styles.wrap}>
      <h3 className={styles.title}>Brokers</h3>
      <div className={styles.grid}>{brokers.map((b) => <BrokerCard key={b.id} b={b} busy={busy} onConnect={() => { setConnecting(b) }} onDisconnect={() => { setLeaving(b) }} />)}</div>
      <h3 className={styles.title}>Alerts to you</h3>
      <div className={styles.pair}>{channels.map((c) => (c.id === 'telegram' ? <TelegramCard key={c.id} c={c} onChanged={changed} /> : <EmailCard key={c.id} c={c} onChanged={changed} />))}</div>
      {connecting ? <ConnectDialog key={connecting.id} broker={connecting} onClose={() => { setConnecting(null); reload() }} onDone={(t) => { onNotice('ok', t); reload() }} /> : null}
      <ConfirmDialog open={leaving !== null} danger title={`Disconnect ${leaving?.label ?? ''}?`} confirmLabel="Disconnect" message="Orders can no longer be sent there, and its prices stop. Its history stays, and you can connect it again any time." onConfirm={disconnect} onCancel={() => { setLeaving(null) }} />
    </div>
  )
}
