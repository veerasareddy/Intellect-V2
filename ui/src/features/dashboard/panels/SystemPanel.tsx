import type { HealthSnapshot } from '@/data/health'
import { Gauge } from '@/shared/Gauge'
import { KeyValueRow } from '@/shared/KeyValueRow'
import { Panel } from '@/shared/Panel'
import { formatUptime } from '../logic/format'
import { cpuTone, latencyTone, memoryPercent, memoryTone } from '../logic/gauges'
import styles from './SystemPanel.module.css'

type System = HealthSnapshot['data']['system']

function BrokerDots({ system }: { system: System }) {
  const brokers: readonly (readonly [string, boolean | undefined])[] = [
    ['TWS', system.broker_connected], ['DXFeed', system.dxfeed_connected], ['Tastytrade', system.tastytrade_connected],
    ['Tradier', system.tradier_connected], ['Schwab', system.schwab_connected],
  ]
  return (
    <span className={styles.brokers}>
      {brokers.map(([name, connected]) => (
        <span key={name} className={styles.broker} data-on={connected === true}>
          <span className={styles.dot} />{name}
        </span>
      ))}
    </span>
  )
}

function Process({ process }: { process: NonNullable<HealthSnapshot['process_metrics']> }) {
  const memory = process.memory_mb ?? process.rss_mb
  const tone = memoryTone(process.memory_status)
  return (
    <>
      <hr className={styles.rule} />
      <KeyValueRow label="CPU" tone={cpuTone(process.cpu_percent)}>{process.cpu_percent}%</KeyValueRow>
      <KeyValueRow label="Memory" tone={tone}>
        <Gauge size="small" percent={memoryPercent(memory, process.restart_mb ?? 2000)} tone={tone} label="Memory use against the restart threshold" />
        <span title={process.memory_source === 'phys_footprint' ? `Physical footprint (RSS ${String(process.rss_mb)} MB)` : 'RSS'}>{memory} MB</span>
      </KeyValueRow>
      <KeyValueRow label="Threads">{process.threads}</KeyValueRow>
      <KeyValueRow label="Open FDs">{process.open_fds ?? '—'}</KeyValueRow>
      {process.uptime_seconds > 0 ? <KeyValueRow label="Uptime" tone="muted">{formatUptime(process.uptime_seconds)}</KeyValueRow> : null}
      <KeyValueRow label="GC Cycles" tone="muted">{process.gc_collections}</KeyValueRow>
      {process.db_size_mb != null ? <KeyValueRow label="DB Size" tone="muted">{process.db_size_mb} MB</KeyValueRow> : null}
    </>
  )
}

function Latency({ broker }: { broker: NonNullable<HealthSnapshot['broker_metrics']> }) {
  if (broker.latency_ms == null) return <KeyValueRow label="Latency" tone="muted">{broker.last_ping_age_s == null ? '…' : '—'}</KeyValueRow>
  const stale = broker.last_ping_age_s != null && broker.last_ping_age_s > 40
  return (
    <KeyValueRow label="Latency" tone={latencyTone(broker.latency_ms)}>
      {broker.latency_ms}ms{stale ? <span className={styles.ago}>({Math.round(broker.last_ping_age_s ?? 0)}s ago)</span> : null}
    </KeyValueRow>
  )
}

export function SystemPanel({ snapshot }: { snapshot: HealthSnapshot }) {
  const { system, es_gate: gate, greek_streaming: greeks, strategy_scanners: scanners } = snapshot.data
  const process = snapshot.process_metrics
  return (
    <Panel title="⚙️ System">
      {system.dry_run ? <div className={styles.dryRun}>⚠️ DRY RUN — Orders logged only</div> : null}
      <KeyValueRow label="ES Gate" tone={gate.open ? 'good' : 'bad'}>{gate.label}</KeyValueRow>
      <KeyValueRow label="Running" tone={system.running ? 'good' : 'bad'}>{system.running ? 'YES' : 'NO'}</KeyValueRow>
      <KeyValueRow label="PID">{system.pid ?? '—'}</KeyValueRow>
      <KeyValueRow label="Brokers"><BrokerDots system={system} /></KeyValueRow>
      <KeyValueRow label="Shutdown">{system.shutdown ? 'YES' : 'NO'}</KeyValueRow>
      <KeyValueRow label="Greeks">{Object.values(greeks).reduce((a, b) => a + b, 0)} streaming</KeyValueRow>
      <KeyValueRow label="Scanners">{scanners.length}</KeyValueRow>
      {process ? <Process process={process} /> : null}
      {process && snapshot.broker_metrics ? <Latency broker={snapshot.broker_metrics} /> : null}
    </Panel>
  )
}
