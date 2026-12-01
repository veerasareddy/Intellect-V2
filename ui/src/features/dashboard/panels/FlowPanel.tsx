import type { FlowEnvelope, FlowPoint } from '@/data/flow'
import { currencyOf, useInstruments } from '@/data/instruments'
import { formatMoney } from '@/shared/money'
import { Panel } from '@/shared/Panel'
import { formatClock } from '../logic/format'
import { expiryLabel, flowWaitingReason, summariseFlow, type Bias } from '../logic/flowSummary'
import { FlowChart } from './FlowChart'
import styles from './FlowPanel.module.css'

type MetricTone = 'calls' | 'puts' | 'up' | 'down' | 'neutral'

function Metric({ label, value, tone, sub, narrow = false }: { label: string; value: string; tone: MetricTone; sub?: string; narrow?: boolean }) {
  return (
    <div className={styles.metric} data-tone={tone} data-narrow={narrow}>
      <div className={styles.metricLabel}>{label}</div>
      <div className={styles.metricValue}>{value}</div>
      {sub ? <div className={styles.metricSub}>{sub}</div> : null}
    </div>
  )
}

const biasTone = (bias: Bias): MetricTone => (bias === 'BULLISH' ? 'up' : bias === 'BEARISH' ? 'down' : 'neutral')

type FlowData = NonNullable<FlowEnvelope['data']>


function Metrics({ flow, currency }: { flow: FlowData | null | undefined; currency: string | null }) {
  const { net, ratio, bias } = summariseFlow(flow)
  return (
    <div className={styles.metrics}>
      <Metric label="CALLS" value={flow ? formatMoney(flow.call_premium, currency) : '—'} tone="calls" />
      <Metric label="PUTS" value={flow ? formatMoney(flow.put_premium, currency) : '—'} tone="puts" />
      <Metric label="NET" value={net == null ? '—' : formatMoney(net, currency, { sign: true })} tone={net == null ? 'neutral' : net >= 0 ? 'up' : 'down'} />
      <Metric label="C/P" value={ratio == null ? '—' : ratio.toFixed(2)} tone={biasTone(bias)} sub={bias} narrow />
    </div>
  )
}

function ChartBox({ bias, history, timestamp }: { bias: Bias; history: readonly FlowPoint[]; timestamp: string | null | undefined }) {
  return (
    <div className={styles.chart} data-bias={biasTone(bias)}>
      <FlowChart points={history} />
      <span className={styles.bias}>{bias}</span>
      <span className={styles.count}>{history.length}pts</span>
      <span className={styles.legend}><b className={styles.callsKey}>● Calls</b><b className={styles.putsKey}>● Puts</b></span>
      <span className={styles.time}>{formatClock(timestamp)}</span>
    </div>
  )
}

function RangeLabel({ flow }: { flow: FlowData | null | undefined }) {
  const basis = flow?.basis ? `${flow.basis.charAt(0).toUpperCase()}${flow.basis.slice(1)}` : 'Mid'
  const expiry = expiryLabel(flow?.expiry)
  return <span className={styles.range}>{expiry ? `${expiry} · ` : ''}ATM±2 · {basis} · 30s</span>
}

interface FlowPanelProps {
  readonly symbol: string
  readonly atm: number | null | undefined
  readonly snapshot: FlowEnvelope | null
  readonly history: readonly FlowPoint[]
}

export function FlowPanel({ symbol, atm, snapshot, history }: FlowPanelProps) {
  const flow = snapshot?.data
  const currency = currencyOf(useInstruments().instruments, symbol)
  const waiting = !snapshot || (snapshot.status !== 'live' && snapshot.status !== 'warming')
  return (
    <Panel title={`📊 ${symbol} 0DTE FLOW`} headerRight={<RangeLabel flow={flow} />} bodyClassName={styles.body}>
      {waiting ? (
        <div className={styles.waiting}>{snapshot?.status === 'warming' ? '🔥' : '⏳'} {flowWaitingReason(snapshot, symbol, atm)}</div>
      ) : (
        <div className={styles.layout}>
          <ChartBox bias={summariseFlow(flow).bias} history={history} timestamp={snapshot.timestamp} />
          <Metrics flow={flow} currency={currency} />
        </div>
      )}
    </Panel>
  )
}
