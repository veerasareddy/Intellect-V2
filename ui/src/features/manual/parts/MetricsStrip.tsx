import type { VixLevel } from '@/contract/types'
import type { Manual } from '@/data/manual'
import type { Positions } from '@/data/positions'
import { formatMoney } from '@/shared/money'
import { pnlTone } from '@/shared/tone'
import { totalText } from '../logic/totals'
import { RuleGauges } from './RuleGauges'
import styles from './MetricsStrip.module.css'
function Metric({ label, value, tone }: { label: string; value: string; tone?: string }) {
  return <div className={styles.metric} data-tone={tone}><span>{label}</span><strong>{value}</strong></div>
}
/** Which broker does what, as the old sample data has it. */
function split(data: Manual): string {
  const data_ = data.venues.find((v) => v.data), exec = data.venues.find((v) => v.exec)
  if (!data_ || !exec) return 'No broker supplies this instrument'
  return data_.id === exec.id ? `${data_.label} supplies prices and takes orders` : `Split: ${data_.label} = prices → ${exec.label} = orders`
}
/** Inside the app the prices are the engine's, so the sample data's word on who supplies them is not said. */
function ordersOnly(data: Manual): string {
  const exec = data.venues.find((v) => v.exec)
  return exec ? `${exec.label} takes the orders` : 'No broker takes orders of this instrument'
}
function Venues({ data, inApp }: { data: Manual; inApp: boolean }) {
  return (
    <div className={styles.venues}>
      <div className={styles.chips}>
        {data.venues.map((v) => (
          <span key={v.id} className={styles.venue} data-linked={v.linked} data-state={v.state}>
            <b>{v.label}</b>{v.data && !inApp ? <i>DATA</i> : null}{v.exec ? <i>EXEC</i> : null}<em>{v.linked ? (v.net_liq === null ? v.state : formatMoney(v.net_liq, data.currency, { whole: true })) : 'not set up'}</em>
          </span>
        ))}
      </div>
      <p className={styles.split}>{inApp ? ordersOnly(data) : split(data)}</p>
    </div>
  )
}
/** The day at a glance beside the ticket: P&L, positions, orders, capital, the VIX regime, the trend decision, and which broker does what. */
export function MetricsStrip({ data, strip, inApp, vix, vixQuality }: { data: Manual; strip: Positions | null; inApp: boolean; vix: VixLevel | null; vixQuality: string | null }) {
  const currencies = strip?.positions.map((p) => p.currency) ?? []
  const pnl = strip?.summary.net_pnl ?? 0
  return (
    <div className={styles.strip}>
      <Metric label="Net P/L" value={strip ? totalText(pnl, currencies, { sign: true }) : '—'} tone={strip ? pnlTone(pnl) : 'none'} />
      <Metric label="Positions" value={strip ? String(strip.summary.positions) : '—'} />
      <Metric label="Orders" value={strip ? String(strip.summary.working_orders) : '—'} />
      <Metric label="Ticket capital" value={formatMoney(data.defaults.capital, data.currency, { whole: true })} />
      <RuleGauges vix={vix} vixQuality={vixQuality} />
      <Venues data={data} inApp={inApp} />
    </div>
  )
}
