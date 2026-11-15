/**
 * MarketContextPanel — market conditions at trade time.
 *
 * Shows ES/SPX/VIX prices, option spread, and V2 data freshness indicators.
 * Degrades gracefully when data is missing.
 */
import type { MarketContext } from '../../types/tradeStory'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

function Metric({ label, value, color, suffix }: {
  label: string; value: number | null | undefined; color?: string; suffix?: string
}) {
  const display = value == null ? '—' : `${value.toFixed(2)}${suffix || ''}`
  return (
    <div style={{ textAlign: 'center', padding: '4px 8px' }}>
      <div style={{ fontSize: 9, color: '#64748b', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.3px' }}>{label}</div>
      <div style={{ fontSize: 13, color: color || '#cbd5e1', fontWeight: 700, fontFamily: MONO, marginTop: 2 }}>{display}</div>
    </div>
  )
}

function FreshnessRow({ label, ms }: { label: string; ms: number | null | undefined }) {
  if (ms == null) return null
  const color = ms < 100 ? '#4ade80' : ms < 500 ? '#facc15' : '#f87171'
  return (
    <div style={{ display: 'flex', justifyContent: 'space-between', padding: '1px 0', fontSize: 10 }}>
      <span style={{ color: '#64748b' }}>{label}</span>
      <span style={{ color, fontWeight: 700, fontFamily: MONO }}>{ms.toFixed(0)}ms</span>
    </div>
  )
}

export function MarketContextPanel({ ctx }: { ctx: MarketContext }) {
  const moveColor = ctx.es_price_movement != null
    ? (ctx.es_price_movement >= 0 ? '#4ade80' : '#f87171')
    : undefined

  const hasFreshness = ctx.freshness_at_strategy_ms != null
    // freshness_at_hunter_ms removed — HunterLoop retired (kept for legacy display)
    || ctx.freshness_at_option_ms != null

  return (
    <div style={{
      padding: '10px 14px', borderRadius: 8,
      background: 'rgba(15,23,42,0.6)', border: '1px solid rgba(148,163,184,0.1)',
    }}>
      {/* Price metrics */}
      <div style={{
        display: 'flex', flexWrap: 'wrap', gap: 4, justifyContent: 'center',
        paddingBottom: 8, borderBottom: '1px solid rgba(148,163,184,0.08)',
      }}>
        <Metric label="ES @ Signal" value={ctx.es_price_at_signal} />
        <Metric label="ES @ Fill" value={ctx.es_price_at_fill} />
        <Metric label="ES Move" value={ctx.es_price_movement} color={moveColor} />
        <Metric label="SPX" value={ctx.spx_price_at_signal} />
        <Metric label="VIX" value={ctx.vix_at_signal} color="#facc15" />
      </div>

      {/* Option spread */}
      {(ctx.option_bid != null || ctx.option_ask != null) && (
        <div style={{
          display: 'flex', flexWrap: 'wrap', gap: 4, justifyContent: 'center',
          padding: '6px 0', borderBottom: hasFreshness ? '1px solid rgba(148,163,184,0.08)' : 'none',
        }}>
          <Metric label="Bid" value={ctx.option_bid} color="#4ade80" />
          <Metric label="Ask" value={ctx.option_ask} color="#f87171" />
          <Metric label="Spread" value={ctx.option_spread} color={
            ctx.option_spread != null ? (ctx.option_spread <= 0.10 ? '#4ade80' : ctx.option_spread <= 0.30 ? '#facc15' : '#f87171') : undefined
          } />
        </div>
      )}

      {/* V2 data freshness */}
      {hasFreshness && (
        <div style={{ paddingTop: 6 }}>
          <div style={{ fontSize: 9, color: '#475569', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px', marginBottom: 4 }}>
            Data Freshness at Decision
          </div>
          <FreshnessRow label="Strategy" ms={ctx.freshness_at_strategy_ms} />
          {/* freshness_at_hunter_ms removed — HunterLoop retired */}
          <FreshnessRow label="Option" ms={ctx.freshness_at_option_ms} />
          <FreshnessRow label="Sizing" ms={ctx.freshness_at_sizing_ms} />
          <FreshnessRow label="Order" ms={ctx.freshness_at_order_ms} />
        </div>
      )}
    </div>
  )
}
