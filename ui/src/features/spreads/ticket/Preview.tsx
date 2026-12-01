import type { SpreadPreflight } from '@/data/spreads'
import { money, netText, spreadCount } from '../logic/format'
import type { SpreadCheckState } from './usePreflightSpread'
import { PayoffChart } from './PayoffChart'
import styles from './Preview.module.css'
const ICON = { PASS: '✓', WARN: '!', FAIL: '✕' } as const
function Legs({ r, currency }: { r: SpreadPreflight; currency: string }) {
  return (
    <table className={styles.legs} aria-label="Legs of this spread">
      <thead><tr><th scope="col">Leg</th><th scope="col">Side</th><th scope="col" data-num="true">Delta</th><th scope="col" data-num="true">Bid</th><th scope="col" data-num="true">Ask</th></tr></thead>
      <tbody>{r.legs.map((l) => <tr key={l.contract_id}><td className={styles.leg}>{l.label}</td><td data-side={l.side}>{l.side === 'SELL' ? 'Sell' : 'Buy'}</td><td data-num="true">{l.delta.toFixed(2)}</td><td data-num="true">{money(l.bid, currency)}</td><td data-num="true">{money(l.ask, currency)}</td></tr>)}</tbody>
    </table>
  )
}
function Numbers({ r, currency }: { r: SpreadPreflight; currency: string }) {
  const x = r.resolved
  const rows: readonly (readonly [string, string])[] = [
    ['You', `${x.credit ? 'sell' : 'buy'} ${spreadCount(x.qty)}`], ['At', netText(x.net, x.credit, currency)],
    ['Most you can lose', money(x.max_loss, currency)], ['Most you can make', x.max_profit === null ? 'Not capped' : money(x.max_profit, currency)],
    ['Take profit at', money(x.take_profit_net, currency)], ['Stop at', x.stop_loss_net === null ? '—' : money(x.stop_loss_net, currency)],
  ]
  return <dl className={styles.numbers}>{rows.map(([k, v]) => <div key={k}><dt>{k}</dt><dd>{v}</dd></div>)}</dl>
}
function Checks({ r }: { r: SpreadPreflight }) {
  const loud = r.checks.filter((c) => c.result !== 'PASS')
  return (
    <div>
      {loud.length > 0 ? <ul className={styles.checks} aria-label="Checks needing attention">{loud.map((c) => <li key={c.name} data-result={c.result}><span aria-hidden="true">{ICON[c.result]}</span><span><strong>{c.label}</strong><em>{c.detail}</em><span className={styles.sr}> {c.result}</span></span></li>)}</ul> : null}
      <details className={styles.details}>
        <summary>{loud.length === 0 ? `All ${String(r.checks.length)} checks pass` : `${String(r.checks.length - loud.length)} more checks pass`}</summary>
        <ul className={styles.checks} aria-label="Checks that pass">{r.checks.filter((c) => c.result === 'PASS').map((c) => <li key={c.name} data-result="PASS"><span aria-hidden="true">{ICON.PASS}</span><span><strong>{c.label}</strong></span></li>)}</ul>
      </details>
    </div>
  )
}
const WAITING: Readonly<Record<string, string>> = { idle: 'Choose a size and a price to see the spread.', checking: 'Building the spread from the live chain…' }
/** The spread as the engine built it: its legs from the live chain, what it makes and loses at expiry, the numbers, and every check in words. */
export function Preview({ state, currency }: { state: SpreadCheckState; currency: string }) {
  if (state.status === 'refused') return <p className={styles.waiting} role="alert">{state.message}</p>
  if (state.status !== 'ready') return <p className={styles.waiting} role="status">{WAITING[state.status]}</p>
  const r = state.result
  return (
    <div className={styles.preview} data-pending={state.pending}>
      <Legs r={r} currency={currency} />
      <PayoffChart points={r.resolved.payoff} spot={r.spot} breakevens={r.resolved.breakevens} currency={currency} maxProfit={r.resolved.max_profit} maxLoss={r.resolved.max_loss} />
      <Numbers r={r} currency={currency} />
      <Checks r={r} />
    </div>
  )
}
