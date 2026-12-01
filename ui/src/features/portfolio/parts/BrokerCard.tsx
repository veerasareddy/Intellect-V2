import type { PortfolioAccount } from '@/data/portfolio'
import { formatMoney } from '@/shared/money'
import { dayTradesText, dayTradesTone } from '../logic/dayTrades'
import { showsFigures, stateWord } from '../logic/brokerState'
import styles from './BrokerCard.module.css'
import { pnlTone } from '@/shared/tone'
function Field({ label, value, tone, size, span }: { label: string; value: string; tone?: string | undefined; size?: 'big' | 'mid' | undefined; span?: boolean }) {
  return (
    <div className={span ? styles.span : undefined}>
      <div className={styles.label}>{label}</div>
      <div className={styles.value} data-tone={tone} data-size={size}>{value}</div>
    </div>
  )
}
function Figures({ a }: { a: PortfolioAccount }) {
  const money = (n: number | null, options?: { sign?: boolean; whole?: boolean }): string => (n === null ? '—' : formatMoney(n, a.currency, options))
  return (
    <div className={styles.grid}>
      <Field label="Net Liquidation" value={money(a.net_liq, { whole: true })} size="big" tone="white" />
      <Field label="Buying Power" value={money(a.buying_power, { whole: true })} size="big" tone="gold" />
      <Field label="Today P/L" value={money(a.today_pnl, { sign: true })} tone={pnlTone(a.today_pnl)} />
      <Field label="Positions" value={a.positions === null ? '—' : `${String(a.positions)} open`} />
      <Field label="Cash" value={money(a.cash)} tone="muted" />
      <Field label="Day Trades Left" value={dayTradesText(a.day_trades)} tone={`day-${dayTradesTone(a.day_trades)}`} />
      {a.all_time_pnl === null ? null : <Field label="All-Time P/L" value={money(a.all_time_pnl, { sign: true })} tone={pnlTone(a.all_time_pnl)} span />}
    </div>
  )
}
/** One broker account. Not linked: a quiet placeholder. Linked but not connected: no figures, only the state. */
export function BrokerCard({ account }: { account: PortfolioAccount }) {
  if (!account.linked) {
    return (
      <section className={styles.slot} aria-label={`${account.label}, not linked`}>
        <span className={styles.slotDot} aria-hidden="true" />
        <span className={styles.slotName}>{account.label.toUpperCase()}</span>
        <span className={styles.slotNote}>not linked</span>
      </section>
    )
  }
  const connected = showsFigures(account)
  return (
    <section className={styles.card} data-connected={connected} aria-label={account.label}>
      <header className={styles.head}>
        <span className={styles.dot} aria-hidden="true" />
        <h2 className={styles.name}>{account.label.toUpperCase()}</h2>
        <span className={styles.tag}>{[account.account, account.environment, stateWord(account.state)].filter(Boolean).join(' · ')}</span>
      </header>
      {connected ? <Figures a={account} /> : <p className={styles.off}>{account.state === 'READY' ? 'No figures reported yet' : `Not connected (${stateWord(account.state)})`}</p>}
    </section>
  )
}
