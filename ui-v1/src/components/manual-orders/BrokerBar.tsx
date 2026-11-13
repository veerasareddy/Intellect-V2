/**
 * BrokerBar — Horizontal pill bar showing ALL known brokers, always.
 *
 * Every broker (IBKR, Tastytrade, Tradier, Schwab) is always visible so
 * the user can always choose where to route a manual order.
 *
 * Visual states:
 *   • Gold dot  = connected (buying power shown)
 *   • Amber dot = configured as EXEC/DATA but not yet connected (connecting…)
 *   • Grey dot  = available but not yet linked (shows "link in Profile" hint)
 *
 * Role badges: [DATA] = greeks/chains source, [EXEC] = orders routed here.
 * These reflect whatever is set in Config → Broker Connections.
 */
import { useCallback, useEffect, useRef, useState } from 'react'
import { fetchBrokerStatus, type BrokerStatus } from '../../services/manualOrdersApi'
import { connectBroker, errorText, onBrokersChanged, type BrokerName } from '../../services/brokersApi'

/* ── Brand gold accent ─────────────────────────────────────────────── */
const ACCENT = {
  gold:        '#c9a84c',
  goldLight:   '#e8d48b',
  goldMuted:   '#8b7a3a',
  goldBg:      'rgba(201,168,76,0.10)',
  goldBorder:  'rgba(201,168,76,0.35)',
  goldGlow:    'rgba(201,168,76,0.25)',
  offBorder:   'rgba(148,163,184,0.10)',
  offBg:       'rgba(255,255,255,0.02)',
  textPrimary: '#f0e6c8',
  textMuted:   'rgba(255,255,255,0.5)',
}

const BROKER_LABELS: Record<string, string> = {
  ibkr:       'IBKR',
  tradier:    'Tradier',
  tastytrade: 'Tastytrade',
  schwab:     'Schwab',
}

// Canonical display order — always shown in this order
const ALL_BROKERS = ['ibkr', 'tastytrade', 'tradier', 'schwab']

function formatBP(bp: number, currency: string): string {
  if (bp <= 0) return ''
  if (currency === 'INR') return `₹${(bp / 1000).toFixed(0)}k`
  if (bp >= 1_000_000)   return `$${(bp / 1_000_000).toFixed(1)}M`
  if (bp >= 1_000)       return `$${(bp / 1_000).toFixed(0)}k`
  return `$${bp.toFixed(0)}`
}

interface BrokerConfig {
  data_broker:      string
  execution_broker: string
  same_broker:      boolean
  environment:      string
}

interface BrokerBarProps {
  selectedBroker:   string
  onSelectBroker:   (broker: string) => void
}

export function BrokerBar({ selectedBroker, onSelectBroker }: BrokerBarProps) {
  const [brokers, setBrokers] = useState<BrokerStatus[]>([])
  const [config,  setConfig]  = useState<BrokerConfig>({
    data_broker: 'ibkr', execution_broker: 'ibkr', same_broker: true, environment: 'paper',
  })
  const [loading, setLoading] = useState(true)
  const [connecting, setConnecting] = useState('')
  const [connectError, setConnectError] = useState('')
  const mounted = useRef(true)

  const load = useCallback(async () => {
    try {
      const data = await fetchBrokerStatus()
      if (mounted.current) {
        setBrokers(data.brokers || [])
        setConfig(data.config || {
          data_broker: 'ibkr', execution_broker: 'ibkr', same_broker: true, environment: 'paper',
        })
        setLoading(false)
      }
    } catch { /* silently keep previous state */ }
  }, [])

  useEffect(() => {
    mounted.current = true
    load()
    // Poll every 5s, and refresh at once whenever a broker is connected,
    // switched or removed anywhere in the app.
    const interval = setInterval(load, 5_000)
    const off = onBrokersChanged(load)
    return () => { mounted.current = false; clearInterval(interval); off() }
  }, [load])

  // Same Connect as the Brokers page (POST /api/brokers/{broker}/connect).
  async function connectInline(name: string) {
    setConnecting(name); setConnectError('')
    const r = await connectBroker(name as BrokerName)
    if (!r.ok) setConnectError(`${BROKER_LABELS[name] || name}: ${errorText(r)}`)
    setConnecting('')
    load()
  }

  function openBrokersPage() {
    sessionStorage.setItem('intellect_config_open_section', 'broker_connections')
    window.location.hash = 'config'
  }

  if (loading && brokers.length === 0) {
    return <div style={{ padding: '8px 0', opacity: 0.4, fontSize: 11 }}>Loading brokers…</div>
  }

  // Build the full display list — every known broker always present
  const brokerMap = new Map(brokers.map(b => [b.name, b]))

  const displayBrokers = ALL_BROKERS.map(name => {
    const live = brokerMap.get(name)
    return {
      name,
      connected:        live?.connected       ?? false,
      simulated:        live?.simulated       ?? false,
      state:            live?.state           ?? (live ? '' : 'not_linked'),
      detail:           live?.detail          ?? '',
      buying_power:     live?.buying_power     ?? 0,
      net_liquidation:  live?.net_liquidation  ?? 0,
      currency:         live?.currency         ?? 'USD',
      account_id:       live?.account_id       ?? '',
      environment:      live?.environment      ?? '',
      isExecBroker:     config.execution_broker === name,
      isDataBroker:     config.data_broker      === name,
    }
  })

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>

      {/* ── Broker pills — all brokers, always ─────────────────────── */}
      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
        {displayBrokers.map(broker => {
          const isSelected  = selectedBroker  === broker.name
          const isActive    = broker.isExecBroker || broker.isDataBroker
          const bp          = formatBP(broker.buying_power, broker.currency)

          return (
            <button
              key={broker.name}
              onClick={() => onSelectBroker(broker.name)}
              style={{
                display: 'flex', alignItems: 'center', gap: 8,
                padding: '7px 16px', borderRadius: 20,
                border: `1.5px solid ${
                  isSelected ? ACCENT.goldBorder :
                  isActive   ? 'rgba(201,168,76,0.22)' :
                  ACCENT.offBorder
                }`,
                background: isSelected
                  ? `linear-gradient(135deg,${ACCENT.goldBg},rgba(201,168,76,0.04))`
                  : isActive ? 'rgba(201,168,76,0.04)'
                  : ACCENT.offBg,
                cursor:     'pointer',
                transition: 'all 0.2s ease',
                opacity: broker.connected ? 1 : isActive ? 0.72 : 0.38,
                boxShadow: isSelected
                  ? `0 0 16px ${ACCENT.goldGlow},inset 0 1px 0 rgba(255,255,255,0.04)`
                  : 'inset 0 1px 0 rgba(255,255,255,0.02)',
              }}
              title={
                `${BROKER_LABELS[broker.name] || broker.name}` +
                (broker.isDataBroker  ? ' · DATA source (greeks/chains)' : '') +
                (broker.isExecBroker  ? ' · EXEC target (orders routed here)' : '') +
                (!broker.connected    ? ` — ${broker.detail || 'not connected yet'}` : broker.account_id ? ` · ${broker.account_id}` : '') +
                (broker.simulated
                  ? ' · PAPER SIMULATOR — simulated balance, not your real account. ' +
                    'Switch to Live in Config → Broker Connections.'
                  : '')
              }
            >
              {/* Status dot */}
              <span style={{
                width: 8, height: 8, borderRadius: '50%', flexShrink: 0,
                background: broker.connected ? ACCENT.gold
                          : isActive         ? '#f59e0b'
                          : '#3f4f63',
                boxShadow: broker.connected && isSelected ? `0 0 8px ${ACCENT.goldGlow}` : 'none',
                border: `1px solid ${isSelected ? 'rgba(201,168,76,0.4)' : 'rgba(148,163,184,0.15)'}`,
              }} />

              {/* Label */}
              <span style={{
                color: isSelected    ? ACCENT.textPrimary
                     : broker.connected ? 'rgba(226,232,240,0.88)'
                     : isActive      ? 'rgba(226,232,240,0.6)'
                     : 'rgba(255,255,255,0.32)',
                fontWeight: broker.connected || isActive ? 700 : 500,
                fontSize: 12, letterSpacing: '0.5px',
              }}>
                {BROKER_LABELS[broker.name] || broker.name.toUpperCase()}
              </span>

              {/* Role badges */}
              {broker.isDataBroker && (
                <span style={{
                  fontSize: 8, fontWeight: 700, padding: '2px 5px', borderRadius: 4,
                  background: 'rgba(201,168,76,0.12)', color: ACCENT.goldLight,
                  letterSpacing: '0.5px', border: '1px solid rgba(201,168,76,0.18)',
                }}>DATA</span>
              )}
              {broker.isExecBroker && (
                <span style={{
                  fontSize: 8, fontWeight: 700, padding: '2px 5px', borderRadius: 4,
                  background: 'rgba(251,191,36,0.12)', color: '#fbbf24',
                  letterSpacing: '0.5px', border: '1px solid rgba(251,191,36,0.22)',
                }}>EXEC</span>
              )}
              {broker.connected && broker.simulated && (
                <span data-testid={`broker-sim-badge-${broker.name}`} style={{
                  fontSize: 8, fontWeight: 700, padding: '2px 5px', borderRadius: 4,
                  background: 'rgba(148,163,184,0.14)', color: '#cbd5e1',
                  letterSpacing: '0.5px', border: '1px dashed rgba(148,163,184,0.45)',
                }}>SIM</span>
              )}

              {/* Right side: buying power OR state hint */}
              {broker.connected && bp ? (
                <span style={{
                  color: isSelected ? 'rgba(201,168,76,0.8)' : ACCENT.textMuted,
                  fontSize: 11, fontWeight: 600, fontFamily: 'ui-monospace,monospace',
                }}>
                  {bp}
                </span>
              ) : !broker.connected && broker.name !== 'ibkr' ? (
                <span
                  role="button"
                  data-testid={`broker-chip-connect-${broker.name}`}
                  onClick={e => {
                    e.stopPropagation()
                    if (connecting) return
                    if (broker.state === 'not_connected' || broker.state === 'error') connectInline(broker.name)
                    else openBrokersPage()
                  }}
                  style={{
                    fontSize: 10, fontWeight: 700, padding: '2px 8px', borderRadius: 10, cursor: 'pointer',
                    color: ACCENT.goldLight, border: `1px solid ${ACCENT.goldBorder}`, background: ACCENT.goldBg,
                  }}
                >
                  {connecting === broker.name ? 'Connecting…'
                    : broker.state === 'not_connected' || broker.state === 'error' ? 'Connect' : 'Set up'}
                </span>
              ) : null}
            </button>
          )
        })}
      </div>

      {connectError && (
        <div role="alert" style={{ fontSize: 11, color: '#f87171', paddingLeft: 4 }}>{connectError}</div>
      )}

      {/* ── Mode hint line ──────────────────────────────────────────── */}
      {!config.same_broker ? (
        <div style={{
          fontSize: 10, color: 'rgba(255,255,255,0.32)', paddingLeft: 4,
          display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap',
        }}>
          <span>⚡ Split:</span>
          <span style={{ color: ACCENT.goldLight }}>
            {BROKER_LABELS[config.data_broker] || config.data_broker} = data
          </span>
          <span style={{ color: 'rgba(255,255,255,0.2)' }}>→</span>
          <span style={{ color: '#fbbf24' }}>
            {BROKER_LABELS[config.execution_broker] || config.execution_broker} = orders
          </span>
        </div>
      ) : config.execution_broker && config.execution_broker !== 'ibkr' ? (
        <div style={{ fontSize: 10, color: 'rgba(255,255,255,0.28)', paddingLeft: 4 }}>
          Orders → <span style={{ color: '#fbbf24', fontWeight: 700 }}>
            {BROKER_LABELS[config.execution_broker] || config.execution_broker}
          </span>
          <span style={{ color: 'rgba(255,255,255,0.18)', marginLeft: 6 }}>
            (change in Config → Broker Connections)
          </span>
        </div>
      ) : null}
    </div>
  )
}
