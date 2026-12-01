// Mock alert dispatcher (17-alerts). Alerts are created only from committed journal records
// (REQ-ALR-001), routed through three bounded lanes (REQ-ALR-002) and never block anything
// (REQ-ALR-003). Delivery is simulated: "MOCK — not sent".
import type { AlertView } from './contract/live'
import type { JournalRecord } from './journal'

type Sev = AlertView['severity']
const LANES = { critical: 256, trade: 1024, info: 1024 } as const
type Lane = keyof typeof LANES

/** Every kind of alert the mock raises: what it is called, how serious, which lane carries it, and where it goes (17-alerts). A test keeps this in step with the rules below. */
export interface CatalogueEntry { readonly key: string; readonly label: string; readonly sev: Sev; readonly lane: 'critical' | 'trade' | 'info'; readonly channels: readonly string[]; readonly sample: string }
export const ALERT_CATALOGUE: readonly CatalogueEntry[] = [
  { key: 'venue.disconnected', label: 'A broker disconnected', sev: 'CRITICAL', lane: 'critical', channels: ['in-app', 'telegram', 'email'], sample: 'IBKR is DOWN' },
  { key: 'protection.gap', label: 'A position has no protection', sev: 'CRITICAL', lane: 'critical', channels: ['in-app', 'telegram', 'email'], sample: 'PROTECTION GAP · missing 4 contracts' },
  { key: 'venue.recovered', label: 'A broker reconnected', sev: 'INFO', lane: 'critical', channels: ['in-app', 'telegram', 'email'], sample: 'IBKR is READY' },
  { key: 'shield.action', label: 'A shield acted on a position', sev: 'WARNING', lane: 'trade', channels: ['in-app', 'telegram'], sample: 'Shield RAPID_HARD_STOP → target 2.15' },
  { key: 'order.entry.partial', label: 'An entry order filled', sev: 'INFO', lane: 'trade', channels: ['in-app', 'telegram'], sample: 'BUY 5 SPX 5950C @ 3.10' },
  { key: 'order.exit.filled', label: 'An exit order filled', sev: 'INFO', lane: 'trade', channels: ['in-app', 'telegram'], sample: 'SELL 5 SPX 5950C @ 3.85' },
  { key: 'trade.provisional', label: 'A trade closed, fees pending', sev: 'INFO', lane: 'trade', channels: ['in-app'], sample: 'R-3J9DPQ provisional · fees pending' },
  { key: 'trade.final', label: 'A trade is final', sev: 'INFO', lane: 'trade', channels: ['in-app', 'telegram', 'email'], sample: 'R-3J9DPQ v1 FINAL · net $75.40' },
  { key: 'trade.revised', label: 'A closed trade was corrected', sev: 'WARNING', lane: 'trade', channels: ['in-app', 'telegram', 'email'], sample: 'R-3J9DPQ v2 REVISED · net $71.80' },
  { key: 'mode.dry_run_changed', label: 'Dry Run was switched', sev: 'WARNING', lane: 'info', channels: ['in-app', 'telegram'], sample: 'Dry Run ON for paper' },
  { key: 'vog.go', label: 'A signal passed its final check', sev: 'INFO', lane: 'info', channels: ['in-app', 'telegram'], sample: 'VOG GO · SPX 5950C' },
  { key: 'vog.no_go', label: 'A signal failed its final check', sev: 'INFO', lane: 'info', channels: ['in-app'], sample: 'VOG NO_GO · SPX 5950C' },
  { key: 'vog.insufficient', label: 'A signal had too little history', sev: 'WARNING', lane: 'info', channels: ['in-app'], sample: 'VOG INSUFFICIENT_DATA · SPX 5950C' },
  { key: 'marketdata.recovered', label: 'A price feed recovered', sev: 'INFO', lane: 'info', channels: ['in-app'], sample: 'SPX feed is LIVE' },
  { key: 'marketdata.stale', label: 'A price feed went stale', sev: 'WARNING', lane: 'info', channels: ['in-app'], sample: 'SPX feed is STALE' },
  { key: 'config.applied', label: 'A setting change was saved', sev: 'INFO', lane: 'info', channels: ['in-app'], sample: 'Config v42 applied' },
  { key: 'config.rejected', label: 'A setting change was refused', sev: 'WARNING', lane: 'info', channels: ['in-app'], sample: 'Config rejected: risk.fat_finger_pct' },
]
interface Rule { key: string; sev: Sev; lane: Lane; channels: string[]; text: (r: JournalRecord) => string }

const RULES: Record<string, (r: JournalRecord) => Rule | null> = {
  ExecutionConfirmed: (r) => {
    const p = r.payload as { side: string; qty: number; px: number; contract: string }
    return { key: p.side === 'BUY' ? 'order.entry.partial' : 'order.exit.filled', sev: 'INFO', lane: 'trade', channels: ['in-app', 'telegram'], text: () => `${p.side} ${p.qty} ${p.contract} @ ${(p.px / 1e6).toFixed(2)}` }
  },
  ReceiptIssued: (r) => {
    const p = r.payload as { status: string; net: number; receipt: string; revision: number }
    if (p.status === 'PROVISIONAL') return { key: 'trade.provisional', sev: 'INFO', lane: 'trade', channels: ['in-app'], text: () => `${p.receipt} provisional · fees pending` }
    return { key: p.status === 'REVISED' ? 'trade.revised' : 'trade.final', sev: p.status === 'REVISED' ? 'WARNING' : 'INFO', lane: 'trade', channels: ['in-app', 'telegram', 'email'], text: () => `${p.receipt} v${p.revision} ${p.status} · NET ${(p.net / 1e6).toFixed(2)}` }
  },
  ShieldStateChanged: (r) => ({ key: 'shield.action', sev: 'WARNING', lane: 'trade', channels: ['in-app', 'telegram'], text: () => `Shield ${String(r.payload.rule)} → target ${((r.payload.px as number) / 1e6).toFixed(2)}` }),
  StopLadder: (r) => (r.payload.step === 'RUNG0' || r.payload.step === 'MKT' ? { key: 'shield.action', sev: 'WARNING', lane: 'trade', channels: ['in-app', 'telegram'], text: () => `Exit ladder ${String(r.payload.step)} ${String(r.payload.reason ?? r.payload.note ?? '')}` } : null),
  ProtectionStateUnknown: (r) => ({ key: 'protection.gap', sev: 'CRITICAL', lane: 'critical', channels: ['in-app', 'telegram', 'email'], text: () => `PROTECTION GAP · missing ${String(r.payload.missing)}` }),
  ModeChanged: (r) => ({ key: 'mode.dry_run_changed', sev: 'WARNING', lane: 'info', channels: ['in-app', 'telegram'], text: () => String(r.payload.text) }),
  ConfigVersionApplied: (r) => ({ key: 'config.applied', sev: 'INFO', lane: 'info', channels: ['in-app'], text: () => `Config ${String(r.payload.section)} v${String(r.payload.version)} applied` }),
  ConfigRejected: (r) => ({ key: 'config.rejected', sev: 'WARNING', lane: 'info', channels: ['in-app'], text: () => `Config ${String(r.payload.section)} rejected: ${Object.values(r.payload.errors as object).join(', ')}` }),
  VenueStateChanged: (r) => ({ key: r.payload.state === 'DOWN' ? 'venue.disconnected' : 'venue.recovered', sev: r.payload.state === 'DOWN' ? 'CRITICAL' : 'INFO', lane: 'critical', channels: ['in-app', 'telegram', 'email'], text: () => `${String(r.payload.venue)} ${String(r.payload.state)}` }),
  FeedQualityChanged: (r) => ({ key: r.payload.quality === 'LIVE' ? 'marketdata.recovered' : 'marketdata.stale', sev: r.payload.quality === 'LIVE' ? 'INFO' : 'WARNING', lane: 'info', channels: ['in-app'], text: () => `${String(r.payload.symbol)} feed ${String(r.payload.quality)}` }),
  DecisionRecorded: (r) => {
    const v = r.payload.vog as string | null
    if (!v) return null
    return { key: v === 'GO' ? 'vog.go' : v === 'NO_GO' ? 'vog.no_go' : 'vog.insufficient', sev: v === 'INSUFFICIENT_DATA' ? 'WARNING' : 'INFO', lane: 'info', channels: v === 'GO' ? ['in-app', 'telegram'] : ['in-app'], text: () => `VOG ${v} · ${String(r.payload.contract)} · ${String((r.payload.reasons as string[]).join(', '))}` }
  },
  TestAlert: (r) => ({ key: 'test', sev: 'INFO', lane: 'info', channels: [String(r.payload.channel)], text: () => `TEST message (${String(r.payload.channel)})` }),
}

export class AlertDispatcher {
  readonly alerts: AlertView[] = []
  readonly stats: Record<Lane, { backlog: number; sent: number; failed: number; suppressed: number }> = {
    critical: { backlog: 0, sent: 0, failed: 0, suppressed: 0 }, trade: { backlog: 0, sent: 0, failed: 0, suppressed: 0 }, info: { backlog: 0, sent: 0, failed: 0, suppressed: 0 },
  }
  telegramDown = false
  private n = 0
  private queue: { alert: AlertView; channel: string; nextTs: number }[] = []

  constructor(private dry: () => boolean) {}

  onCommit(r: JournalRecord) {
    const rule = RULES[r.type]?.(r)
    if (!rule) return
    this.n++
    const a: AlertView = {
      alertId: `A${String(this.n).padStart(5, '0')}`, ts: r.ts, key: rule.key, severity: rule.sev, lane: rule.lane,
      text: rule.text(r), acked: false, dry: this.dry(), deliveries: rule.channels.map((c) => ({ channel: c, status: c === 'in-app' ? 'SENT_TO_PROVIDER' : 'QUEUED', attempts: 0 })),
    }
    this.alerts.unshift(a)
    if (this.alerts.length > 300) this.alerts.length = 300
    for (const d of a.deliveries) {
      if (d.channel === 'in-app') continue
      if (this.stats[rule.lane].backlog >= LANES[rule.lane]) { d.status = 'SUPPRESSED'; this.stats[rule.lane].suppressed++; continue } // never wait
      this.stats[rule.lane].backlog++
      this.queue.push({ alert: a, channel: d.channel, nextTs: r.ts + 300 })
    }
  }

  /** Delivery worker: runs after the authorities in each tick, off the trading path. */
  pump(now: number) {
    for (const q of [...this.queue]) {
      if (q.nextTs > now) continue
      const d = q.alert.deliveries.find((x) => x.channel === q.channel)!
      const lane = q.alert.lane as Lane
      d.attempts++
      const fail = q.channel === 'telegram' && this.telegramDown
      if (!fail) { d.status = 'SENT_TO_PROVIDER'; this.stats[lane].sent++; this.stats[lane].backlog--; this.queue.splice(this.queue.indexOf(q), 1); continue }
      if (d.attempts >= 5) { d.status = 'FAILED_PERMANENT'; this.stats[lane].failed++; this.stats[lane].backlog--; this.queue.splice(this.queue.indexOf(q), 1); continue }
      d.status = 'RETRY_SCHEDULED'
      q.nextTs = now + [1000, 4000, 16000, 60000, 300000][d.attempts - 1]!
    }
  }

  ack(id: string) { const a = this.alerts.find((x) => x.alertId === id); if (a) a.acked = true }
}
