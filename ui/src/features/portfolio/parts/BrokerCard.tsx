import type { AccountCard, Amount, Venue, VenueState } from '@/contract/types'
import { amountSign, amountText, venueName } from '@/shared/figures'
import { formatMoney } from '@/shared/money'
import { pnlTone } from '@/shared/tone'
import { dayTradesTone, showsFigures, stateWord } from '../logic/brokerState'
import styles from './BrokerCard.module.css'

function Field({ label, value, tone, size, span, note }: { label: string; value: string; tone?: string | undefined; size?: 'big' | 'mid' | undefined; span?: boolean; note?: string }) {
  return (
    <div className={span ? styles.span : undefined}>
      <div className={styles.label}>{label}</div>
      <div className={styles.value} data-tone={tone} data-size={size}>{value}</div>
      {note === undefined ? null : <p className={styles.note}>{note}</p>}
    </div>
  )
}

const whole = (amount: Amount | null): string => (amount === null ? '—' : formatMoney(Number(amount.amount), amount.currency, { whole: true }))

const balanceNote = (venue: Venue['id']): string => (venue === 'sim' ? 'The simulator has no balance of its own.' : 'The broker has not reported its balances.')

function Totals({ balance }: { balance: AccountCard['balance'] }) {
  return (
    <>
      <Field label="Net Liquidation" value={whole(balance?.net_liquidation ?? null)} size="big" tone="white" />
      <Field label="Buying Power" value={whole(balance?.buying_power ?? null)} size="big" tone="gold" />
    </>
  )
}

function Figures({ venue, card }: { venue: Venue['id']; card: AccountCard }) {
  const balance = card.balance
  const left = balance?.day_trades_left ?? null
  return (
    <div className={styles.grid}>
      <Totals balance={balance} />
      <Field label="Today P/L" value={amountText(card.today_pnl)} tone={pnlTone(amountSign(card.today_pnl))} />
      <Field label="Positions" value={`${String(card.positions)} open`} />
      <Field label="Cash" value={amountText(balance?.cash ?? null, false)} tone="muted" />
      <Field label="Day Trades Left" value={left === null ? '—' : String(left)} tone={`day-${dayTradesTone(left)}`} />
      <Field label="All-Time P/L" value="—" tone="muted" span note="Intellect does not total this for an account yet." />
      {balance === null ? <p className={`${styles.note ?? ''} ${styles.span ?? ''}`}>{balanceNote(venue)}</p> : null}
    </div>
  )
}

interface BrokerCardProps {
  readonly venue: Venue['id']
  /** Null for a broker that has no account linked. */
  readonly account: AccountCard | null
  readonly state: VenueState | null
  readonly environment: string | null
}

/** One broker account. Not linked: a quiet placeholder. Linked but not connected: no figures, only the state. */
export function BrokerCard({ venue, account, state, environment }: BrokerCardProps) {
  const label = venueName(venue)
  if (account === null) {
    return (
      <section className={styles.slot} aria-label={`${label}, not linked`}>
        <span className={styles.slotDot} aria-hidden="true" />
        <span className={styles.slotName}>{label.toUpperCase()}</span>
        <span className={styles.slotNote}>not linked</span>
      </section>
    )
  }
  const connected = showsFigures(venue, state)
  return (
    <section className={styles.card} data-connected={connected} aria-label={label}>
      <header className={styles.head}>
        <span className={styles.dot} aria-hidden="true" />
        <h2 className={styles.name}>{label.toUpperCase()}</h2>
        <span className={styles.tag}>{[account.account, environment?.toUpperCase(), stateWord(venue, state)].filter(Boolean).join(' · ')}</span>
      </header>
      {connected ? <Figures venue={venue} card={account} /> : <p className={styles.off}>Not connected ({stateWord(venue, state)})</p>}
    </section>
  )
}
