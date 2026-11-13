import { useEffect, useRef, useState, useMemo, useCallback, memo } from 'react'
import type { DeltaLadderSnapshot, DeltaLadderRow } from '../../types/manual-orders'
import type { OptionChartTarget } from './OptionChartModal'
import { useOptionBarsPrewarm } from './useOptionBarsPrewarm'

// ── Moxy state types ──────────────────────────────────────────────────────────

interface MoxyState {
  mom_bull:   boolean | null
  accel_up:   boolean | null
  above_zero: boolean | null
  warm:       boolean
}

interface ChainMoxyResponse {
  status:     string
  symbol:     string
  states:     Record<string, MoxyState>
  warm_count: number
  total:      number
}

// ── Moxy state hook — polls /api/options/chain-moxy-states every 30s ─────────
// Returns a stable Map so ChainRow memo comparison works correctly.
// The Map is only replaced when the actual state values change.

function useMoxyStates(symbol: string | null): Map<string, MoxyState> {
  const [stateMap, setStateMap] = useState<Map<string, MoxyState>>(new Map())
  const timerRef  = useRef<ReturnType<typeof setTimeout> | null>(null)
  const mountRef  = useRef(true)
  const prevRef   = useRef<Record<string, MoxyState>>({})

  useEffect(() => {
    mountRef.current = true
    setStateMap(new Map())
    prevRef.current = {}

    const fetchOnce = async () => {
      if (!symbol || !mountRef.current) return
      try {
        const res = await fetch(`/api/options/chain-moxy-states/${encodeURIComponent(symbol)}`)
        if (!res.ok || !mountRef.current) return
        const data: ChainMoxyResponse = await res.json()
        if (data.status !== 'ok' || !data.states) return

        // Only replace the Map when something actually changed — preserves
        // ChainRow memo stability when nothing new happened
        const next = data.states
        const prev = prevRef.current
        let changed = false
        const prevKeys = Object.keys(prev)
        const nextKeys = Object.keys(next)
        if (prevKeys.length !== nextKeys.length) {
          changed = true
        } else {
          for (const k of nextKeys) {
            const p = prev[k], n = next[k]
            if (!p || p.warm !== n.warm || p.mom_bull !== n.mom_bull ||
                p.accel_up !== n.accel_up || p.above_zero !== n.above_zero) {
              changed = true
              break
            }
          }
        }
        if (changed) {
          prevRef.current = next
          setStateMap(new Map(Object.entries(next)))
        }
      } catch { /* network errors are silent — chain still works without moxy */ }
    }

    void fetchOnce()
    const schedule = () => {
      timerRef.current = setTimeout(async () => {
        await fetchOnce()
        if (mountRef.current) schedule()
      }, 30_000)
    }
    schedule()

    return () => {
      mountRef.current = false
      if (timerRef.current) clearTimeout(timerRef.current)
    }
  }, [symbol])

  return stateMap
}

interface DeltaStrikeGridProps {
  snapshot: DeltaLadderSnapshot | null
  onSelectStrike: (strike: number, right: 'C' | 'P', price: number | null, priceType?: 'bid' | 'ask' | 'mid') => void
  onViewChart?: (target: OptionChartTarget) => void
  /** Live open positions — used to overlay position indicators on chain rows */
  positions?: Array<{
    strike?: number; right?: string; option_right?: string
    quantity?: number; unrealized_pnl_dollars?: number; pnl_total?: number
    entry_price?: number; entry_per_contract?: number
    exit_order_price?: number
    symbol?: string; underlying?: string
  }>
  /** Live working orders — used to overlay order indicators on chain rows */
  openOrders?: Array<{
    strike?: number; right?: string; action?: string
    quantity?: number; qty?: number; limit_price?: number; lmt_price?: number
    filled_qty?: number; status?: string
    symbol?: string; underlying?: string
  }>
}

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

/* ── Flash hook for bid/ask price changes ── */
function useFlash(value: number | null | undefined) {
  const prev = useRef(value)
  const [flash, setFlash] = useState<string | null>(null)
  useEffect(() => {
    if (value != null && prev.current != null && value !== prev.current) {
      setFlash(value > prev.current ? '#4ade80' : '#f87171')
      const t = setTimeout(() => setFlash(null), 200)
      prev.current = value
      return () => clearTimeout(t)
    }
    prev.current = value
  }, [value])
  return flash
}

/* ── Merge calls + puts into unified rows by strike ── */
function buildUnifiedRows(snapshot: DeltaLadderSnapshot) {
  const callMap = new Map<number, DeltaLadderRow>()
  const putMap = new Map<number, DeltaLadderRow>()
  const calls = Array.isArray(snapshot.calls) ? snapshot.calls : []
  const puts = Array.isArray(snapshot.puts) ? snapshot.puts : []
  for (const c of calls) callMap.set(c.strike, c)
  for (const p of puts) putMap.set(p.strike, p)

  const allStrikes = new Set<number>()
  calls.forEach((c) => allStrikes.add(c.strike))
  puts.forEach((p) => allStrikes.add(p.strike))
  const sorted = Array.from(allStrikes).sort((a, b) => a - b)

  return sorted.map((strike) => {
    const call = callMap.get(strike) || null
    const put = putMap.get(strike) || null
    const isAtm = (call?.is_atm || put?.is_atm) ?? false
    return { strike, call, put, isAtm }
  })
}

/* ── Cell base styles ── */
const cell: React.CSSProperties = {
  padding: '1px 2px',
  fontSize: 10,
  fontFamily: MONO,
  whiteSpace: 'nowrap',
  overflow: 'hidden',
  textOverflow: 'ellipsis',
  borderBottom: '1px solid rgba(255,255,255,0.03)',
  textAlign: 'right',
  transition: 'color 0.15s, background 0.12s',
  lineHeight: '1.2',
}

const hdr: React.CSSProperties = {
  padding: '2px 2px',
  fontSize: 8,
  fontFamily: MONO,
  color: '#64748b',
  fontWeight: 700,
  textTransform: 'uppercase',
  letterSpacing: '0.6px',
  position: 'sticky',
  top: 0,
  background: '#080f1c',
  borderBottom: '1px solid #1a2640',
  zIndex: 10,
  textAlign: 'right',
  whiteSpace: 'nowrap',
  overflow: 'hidden',
  textOverflow: 'ellipsis',
}

/* ── Price cell with flash + colored background tint ── */
function PriceCell({
  value,
  flash,
  hoverBg,
  bgTint,
  staleColor,
  baseColor,
  onClick,
}: {
  value: number | null
  flash: string | null
  hoverBg: string
  bgTint: string
  staleColor?: string
  baseColor?: string
  onClick: () => void
}) {
  const [hovered, setHovered] = useState(false)
  return (
    <td
      onClick={(e) => { e.stopPropagation(); onClick() }}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      style={{
        ...cell,
        color: staleColor || flash || baseColor || '#e5edf7',
        background: hovered ? hoverBg : bgTint,
        cursor: 'pointer',
        fontWeight: flash ? 800 : 500,
      }}
    >
      {value != null ? value.toFixed(2) : '—'}
    </td>
  )
}

/* ── Format delta display ── */
function formatDelta(delta: number | null, side: 'C' | 'P'): string {
  if (delta == null) return '—'
  const abs = Math.abs(delta)
  // Show as decimal: 0.87, 0.50, 0.13 etc.
  const formatted = abs.toFixed(2)
  return side === 'P' ? `−${formatted}` : formatted
}

/* ── Moxy momentum badge — inline glyph on the delta cell ───────────────────
   Encodes 3 booleans into a single 2-char visual signal.
   Warm=false → nothing (no grey clutter on every row).
   The glyph reads: "is the option building momentum?" at a glance.

   ▲▲ bright green  — bull + accelerating + above zero  (strongest buy signal)
   ▲  green         — bull + above zero   (building, not yet accelerating)
   ↗  dim green     — bull but below zero (early recovery, caution)
   ↘  dim red       — bear but above zero (fading, caution)
   ▼  red           — bear + below zero   (confirmed sell pressure)
   ▼▼ bright red    — bear + decelerating + below zero (strongest sell signal)
──────────────────────────────────────────────────────────────────────────── */
function MoxyBadge({ state }: { state: MoxyState | undefined }) {
  if (!state || !state.warm || state.mom_bull === null) return null
  const { mom_bull, accel_up, above_zero } = state

  type BadgeSpec = { glyph: string; color: string; title: string }
  const spec: BadgeSpec = mom_bull
    ? above_zero
      ? accel_up
        ? { glyph: '▲▲', color: '#4ade80', title: 'BULL · ACCEL UP · ABOVE ZERO — strong call momentum' }
        : { glyph: '▲',  color: '#86efac', title: 'BULL · ABOVE ZERO — call momentum building' }
      : { glyph: '↗',   color: 'rgba(74,222,128,0.55)', title: 'BULL · BELOW ZERO — early recovery' }
    : above_zero
      ? { glyph: '↘',   color: 'rgba(248,113,113,0.55)', title: 'BEAR · ABOVE ZERO — momentum fading' }
      : accel_up
        ? { glyph: '▼',  color: '#fca5a5', title: 'BEAR · BELOW ZERO — sell pressure' }
        : { glyph: '▼▼', color: '#f87171', title: 'BEAR · DECELERATING · BELOW ZERO — strong sell pressure' }

  return (
    <span
      title={spec.title}
      style={{
        fontSize: 8,
        color: spec.color,
        fontWeight: 900,
        lineHeight: 1,
        userSelect: 'none',
        cursor: 'default',
        letterSpacing: '-0.5px',
        // Subtle glow on strong signals only
        textShadow: (spec.glyph === '▲▲' || spec.glyph === '▼▼')
          ? `0 0 6px ${spec.color}`
          : 'none',
      }}
    >
      {spec.glyph}
    </span>
  )
}

/* ── Spread danger pill — shown on the strike center cell ── */
function SpreadPill({ bid, ask }: { bid: number | null | undefined; ask: number | null | undefined }) {
  if (bid == null || ask == null || bid <= 0 || ask <= 0) return null
  const spread = ask - bid
  if (spread <= 0) return null
  const mid = (ask + bid) / 2
  const pct = mid > 0 ? (spread / mid) * 100 : 0
  // Elite thresholds for liquid 0DTE options (ES/SPX/NQ):
  //   < 5%   → tight  (green)  — fill at limit, slippage minimal
  //   5–12%  → moderate (amber) — note it, manageable
  //   > 12%  → wide (red)      — dangerous slippage, reconsider
  const { color, bg, bd, label } = pct < 5
    ? { color: '#4ade80', bg: 'rgba(74,222,128,0.10)', bd: 'rgba(74,222,128,0.25)', label: 'T' }
    : pct < 12
      ? { color: '#fbbf24', bg: 'rgba(251,191,36,0.10)', bd: 'rgba(251,191,36,0.30)', label: 'M' }
      : { color: '#f87171', bg: 'rgba(248,113,113,0.12)', bd: 'rgba(248,113,113,0.40)', label: 'W' }
  return (
    <span
      title={`Spread $${spread.toFixed(2)} = ${pct.toFixed(1)}% of mid  |  T=tight (<5%)  M=moderate (5–12%)  W=wide (>12%)`}
      style={{
        display: 'inline-block',
        fontSize: 7, fontFamily: MONO, fontWeight: 800,
        padding: '0px 3px', borderRadius: 2, lineHeight: '12px',
        color, background: bg, border: `1px solid ${bd}`,
        letterSpacing: '0.2px',
        cursor: 'default', userSelect: 'none',
      }}
    >{label}</span>
  )
}

/* ── Single unified chain row ── */
type ChainRowProps = {
  strike: number
  call: DeltaLadderRow | null
  put: DeltaLadderRow | null
  isAtm: boolean
  underlyingPrice: number | null
  rowIndex: number
  onSelect: (strike: number, right: 'C' | 'P', price: number | null, priceType?: 'bid' | 'ask' | 'mid') => void
  atmRef: React.RefObject<HTMLTableRowElement | null>
  onViewChart?: (target: OptionChartTarget) => void
  symbol: string
  expiry: string
  /** Live Moxy state for the call at this strike (undefined = no data yet) */
  callMoxy?: MoxyState
  /** Live Moxy state for the put at this strike (undefined = no data yet) */
  putMoxy?: MoxyState
  /** Open position at this strike on the call side */
  callPosition?: { qty: number; pnl: number | null; entry: number | null; exitPrice: number | null } | null
  /** Open position at this strike on the put side */
  putPosition?: { qty: number; pnl: number | null; entry: number | null; exitPrice: number | null } | null
  /** Working orders at this strike — both sides, both BUY and SELL */
  strikeOrders?: Array<{ right: 'C' | 'P'; action: 'BUY' | 'SELL'; qty: number; price: number | null }> | null
}

function ChainRowImpl({
  strike, call, put, isAtm, underlyingPrice, rowIndex,
  onSelect, atmRef, onViewChart, symbol, expiry,
  callMoxy, putMoxy,
  callPosition, putPosition, strikeOrders,
}: ChainRowProps) {
  const cBidFlash = useFlash(call?.bid)
  const cAskFlash = useFlash(call?.ask)
  const pBidFlash = useFlash(put?.bid)
  const pAskFlash = useFlash(put?.ask)

  const cStale = call?.stale ? '#fbbf24' : undefined
  const pStale = put?.stale ? '#fbbf24' : undefined

  const dist = underlyingPrice != null ? Math.round(strike - underlyingPrice) : null
  const callItm = underlyingPrice != null && strike < underlyingPrice
  const putItm = underlyingPrice != null && strike > underlyingPrice

  // Subtle row backgrounds — just enough to distinguish ITM/OTM
  const rowBg = isAtm
    ? 'linear-gradient(90deg, rgba(210,177,95,0.06) 0%, rgba(210,177,95,0.13) 50%, rgba(210,177,95,0.06) 100%)'
    : callItm
      ? 'rgba(74,222,128,0.015)'
      : putItm
        ? 'rgba(248,113,113,0.015)'
        : rowIndex % 2 === 0 ? 'transparent' : 'rgba(255,255,255,0.008)'

  // Delta: subtle muted tones, only deep ITM gets color
  const deltaColor = (delta: number | null | undefined, side: 'C' | 'P') => {
    if (delta == null) return '#334155'
    const abs = Math.abs(delta)
    if (side === 'C') {
      if (abs >= 0.6) return '#6ee7b7'   // deep ITM call — soft teal-green
      if (abs >= 0.4) return '#94a3b8'   // near ATM — neutral
      return '#475569'                    // OTM — dim
    } else {
      if (abs >= 0.6) return '#fca5a5'   // deep ITM put — soft rose
      if (abs >= 0.4) return '#94a3b8'
      return '#475569'
    }
  }

  // ── Position & order overlay ─────────────────────────────────────────────
  // Tint the row background when there's an active position or working order
  // at this strike. Subtle — doesn't overwrite ATM gold or ITM tints.
  const hasPos = callPosition || putPosition
  const hasBuyOrder = strikeOrders?.some(o => o.action === 'BUY')
  const hasSellOrder = strikeOrders?.some(o => o.action === 'SELL')
  const activityTint = hasPos
    ? 'rgba(74,222,128,0.035)'
    : hasBuyOrder
      ? 'rgba(34,211,238,0.025)'
      : hasSellOrder
        ? 'rgba(251,191,36,0.025)'
        : null
  const positionBorderLeft = callPosition
    ? callPosition.pnl != null && callPosition.pnl >= 0
      ? '2px solid rgba(74,222,128,0.7)' : '2px solid rgba(248,113,113,0.6)'
    : putPosition
      ? putPosition.pnl != null && putPosition.pnl >= 0
        ? '2px solid rgba(74,222,128,0.7)' : '2px solid rgba(248,113,113,0.6)'
      : undefined

  return (
    <tr
      ref={isAtm ? atmRef : undefined}
      style={{
        background: activityTint
          ? activityTint
          : rowBg,
        fontWeight: isAtm ? 700 : 400,
        borderTop: isAtm ? '1px solid rgba(210,177,95,0.5)' : undefined,
        borderBottom: isAtm ? '1px solid rgba(210,177,95,0.5)' : undefined,
        borderLeft: positionBorderLeft,
      }}
      onMouseEnter={(e) => {
        if (!isAtm) (e.currentTarget as HTMLTableRowElement).style.background = 'rgba(148,163,184,0.06)'
      }}
      onMouseLeave={(e) => {
        (e.currentTarget as HTMLTableRowElement).style.background = rowBg
      }}
    >
      {/* ── CALLS: Δ  Bid  Ask ── */}
      <td style={{
        ...cell, textAlign: 'center',
        color: deltaColor(call?.delta, 'C'),
        fontWeight: 600,
        background: callItm ? 'rgba(74,222,128,0.02)' : undefined,
        padding: '0px 2px',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 2 }}>
          {/* Moxy momentum badge — leftmost in call delta cell */}
          <MoxyBadge state={callMoxy} />
          <span>{call?.delta != null ? Math.abs(call.delta).toFixed(2) : '—'}</span>
          {/* Eye icon — shown when |delta| is in trading range 0.10–0.70 */}
          {call?.delta != null && Math.abs(call.delta) >= 0.10 && Math.abs(call.delta) <= 0.70 && onViewChart && (
            <span
              title={`View option chart: ${symbol} CALL ${strike}`}
              onClick={e => {
                e.stopPropagation()
                onViewChart({
                  symbol,
                  strike,
                  right: 'C',
                  delta: call.delta,
                  bid: call.bid,
                  ask: call.ask,
                  expiry,
                })
              }}
              style={{
                cursor: 'pointer',
                fontSize: 9,
                lineHeight: 1,
                opacity: 0.45,
                color: '#6ee7b7',
                userSelect: 'none',
                transition: 'opacity 0.12s',
                display: 'inline-flex',
                alignItems: 'center',
              }}
              onMouseEnter={e => { (e.currentTarget as HTMLSpanElement).style.opacity = '1' }}
              onMouseLeave={e => { (e.currentTarget as HTMLSpanElement).style.opacity = '0.45' }}
            >
              👁
            </span>
          )}
        </div>
      </td>
      <PriceCell
        value={call?.bid ?? null} flash={cBidFlash}
        hoverBg="rgba(74,222,128,0.10)"
        bgTint={callItm ? 'rgba(74,222,128,0.04)' : 'transparent'}
        staleColor={cStale}
        baseColor="#a7f3d0"
        onClick={() => call && onSelect(call.strike, 'C', call.bid, 'bid')}
      />
      <PriceCell
        value={call?.ask ?? null} flash={cAskFlash}
        hoverBg="rgba(248,113,113,0.10)"
        bgTint={callItm ? 'rgba(248,113,113,0.03)' : 'transparent'}
        staleColor={cStale}
        baseColor="#fecaca"
        onClick={() => call && onSelect(call.strike, 'C', call.ask, 'ask')}
      />

      {/* ── CENTER: Strike ── */}
      <td style={{
        ...cell, textAlign: 'center',
        fontWeight: isAtm ? 800 : 600,
        fontSize: isAtm ? 13 : 12,
        color: isAtm ? '#e2c87a' : dist != null && Math.abs(dist) <= 5 ? '#cbd5e1' : '#64748b',
        background: isAtm ? 'rgba(210,177,95,0.16)' : 'rgba(8,15,28,0.5)',
        borderLeft: isAtm ? '2px solid rgba(210,177,95,0.7)' : '1px solid rgba(255,255,255,0.05)',
        borderRight: isAtm ? '2px solid rgba(210,177,95,0.7)' : '1px solid rgba(255,255,255,0.05)',
        letterSpacing: isAtm ? '0.4px' : '0',
        padding: '2px 4px',
        boxShadow: isAtm ? 'inset 0 0 12px rgba(210,177,95,0.06)' : undefined,
      }}>
        {strike}
        {isAtm ? (
          <span style={{ display: 'block', fontSize: 7, fontWeight: 800, color: '#c9a84c', letterSpacing: '1.8px', lineHeight: 1, marginTop: 1, opacity: 0.9 }}>ATM</span>
        ) : dist != null ? (
          <span style={{
            display: 'block', fontSize: 7, lineHeight: 1, marginTop: 0,
            color: dist > 0 ? 'rgba(248,113,113,0.4)' : 'rgba(74,222,128,0.4)',
          }}>
            {dist > 0 ? `+${dist}` : String(dist)}
          </span>
        ) : null}
        {/* Spread danger pill — uses the call side spread; falls back to put */}
        <div style={{ display: 'flex', justifyContent: 'center', marginTop: 1 }}>
          <SpreadPill bid={call?.bid ?? put?.bid} ask={call?.ask ?? put?.ask} />
        </div>

        {/* ── Position indicator ── */}
        {(callPosition || putPosition) && (() => {
          const pos = callPosition || putPosition!
          const pnl = pos.pnl
          const qty = pos.qty
          const pnlColor = pnl == null ? '#94a3b8' : pnl >= 0 ? '#4ade80' : '#f87171'
          const rightLabel = callPosition ? 'C' : 'P'
          return (
            <div style={{
              marginTop: 2, display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 2,
              padding: '1px 4px', borderRadius: 3,
              background: pnl != null && pnl >= 0 ? 'rgba(74,222,128,0.12)' : 'rgba(248,113,113,0.12)',
              border: `1px solid ${pnl != null && pnl >= 0 ? 'rgba(74,222,128,0.35)' : 'rgba(248,113,113,0.35)'}`,
            }}
            title={`Open ${rightLabel} position: ${qty} contract${qty !== 1 ? 's' : ''}${pos.entry != null ? ` @ $${pos.entry.toFixed(2)}` : ''}${pnl != null ? ` · P/L ${pnl >= 0 ? '+' : ''}$${Math.abs(pnl).toFixed(0)}` : ''}`}
            >
              <span style={{ fontSize: 6, color: pnlColor, fontWeight: 900, fontFamily: MONO }}>●</span>
              <span style={{ fontSize: 7, color: '#94a3b8', fontFamily: MONO, fontWeight: 700 }}>
                {rightLabel}×{qty}
              </span>
              {pnl != null && (
                <span style={{ fontSize: 7, color: pnlColor, fontFamily: MONO, fontWeight: 800 }}>
                  {pnl >= 0 ? '+' : ''}${Math.abs(pnl) >= 1000 ? `${(Math.abs(pnl)/1000).toFixed(1)}k` : Math.abs(pnl).toFixed(0)}
                </span>
              )}
              {pos.exitPrice != null && (
                <span style={{ fontSize: 6, color: '#fbbf24', fontFamily: MONO }}>→{pos.exitPrice.toFixed(2)}</span>
              )}
            </div>
          )
        })()}

        {/* ── Working order indicators ── */}
        {strikeOrders && strikeOrders.length > 0 && (
          <div style={{ marginTop: 2, display: 'flex', flexDirection: 'column', gap: 1, alignItems: 'center' }}>
            {strikeOrders.map((o, i) => {
              const isBuy = o.action === 'BUY'
              const color = isBuy ? '#22d3ee' : '#fbbf24'
              const bg    = isBuy ? 'rgba(34,211,238,0.10)' : 'rgba(251,191,36,0.10)'
              const bd    = isBuy ? 'rgba(34,211,238,0.30)' : 'rgba(251,191,36,0.30)'
              return (
                <div key={i} style={{
                  display: 'flex', alignItems: 'center', gap: 2,
                  padding: '1px 4px', borderRadius: 3, background: bg, border: `1px solid ${bd}`,
                }}
                title={`Working ${o.action} order: ${o.right} ${o.qty} contracts${o.price != null ? ` @ $${o.price.toFixed(2)}` : ' MKT'}`}
                >
                  <span style={{ fontSize: 6, color, fontWeight: 900, fontFamily: MONO }}>◆</span>
                  <span style={{ fontSize: 7, color, fontFamily: MONO, fontWeight: 800 }}>
                    {o.action} {o.right}×{o.qty}{o.price != null ? ` $${o.price.toFixed(2)}` : ' MKT'}
                  </span>
                </div>
              )
            })}
          </div>
        )}
      </td>

      {/* ── PUTS: Bid  Ask  Δ ── */}
      <PriceCell
        value={put?.bid ?? null} flash={pBidFlash}
        hoverBg="rgba(74,222,128,0.10)"
        bgTint={putItm ? 'rgba(248,113,113,0.04)' : 'transparent'}
        staleColor={pStale}
        baseColor="#a7f3d0"
        onClick={() => put && onSelect(put.strike, 'P', put.bid, 'bid')}
      />
      <PriceCell
        value={put?.ask ?? null} flash={pAskFlash}
        hoverBg="rgba(248,113,113,0.10)"
        bgTint={putItm ? 'rgba(248,113,113,0.04)' : 'transparent'}
        staleColor={pStale}
        baseColor="#fecaca"
        onClick={() => put && onSelect(put.strike, 'P', put.ask, 'ask')}
      />
      <td style={{
        ...cell, textAlign: 'center',
        color: deltaColor(put?.delta, 'P'),
        fontWeight: 600,
        background: putItm ? 'rgba(248,113,113,0.02)' : undefined,
        padding: '0px 2px',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 2 }}>
          {/* Eye icon for puts — shown when |delta| is in trading range 0.10–0.70 */}
          {put?.delta != null && Math.abs(put.delta) >= 0.10 && Math.abs(put.delta) <= 0.70 && onViewChart && (
            <span
              title={`View option chart: ${symbol} PUT ${strike}`}
              onClick={e => {
                e.stopPropagation()
                onViewChart({
                  symbol,
                  strike,
                  right: 'P',
                  delta: put.delta,
                  bid: put.bid,
                  ask: put.ask,
                  expiry,
                })
              }}
              style={{
                cursor: 'pointer',
                fontSize: 9,
                lineHeight: 1,
                opacity: 0.45,
                color: '#fca5a5',
                userSelect: 'none',
                transition: 'opacity 0.12s',
                display: 'inline-flex',
                alignItems: 'center',
              }}
              onMouseEnter={e => { (e.currentTarget as HTMLSpanElement).style.opacity = '1' }}
              onMouseLeave={e => { (e.currentTarget as HTMLSpanElement).style.opacity = '0.45' }}
            >
              👁
            </span>
          )}
          <span>{put?.delta != null ? Math.abs(put.delta).toFixed(2) : '—'}</span>
          {/* Moxy momentum badge — rightmost in put delta cell */}
          <MoxyBadge state={putMoxy} />
        </div>
      </td>
    </tr>
  )
}

const ChainRow = memo(ChainRowImpl, (prev, next) => {
  // Custom comparator: only re-render when trading-relevant data changes.
  // This prevents flicker when underlyingPrice ticks between strikes without
  // actually changing the ITM/OTM classification of this row.
  if (prev.strike !== next.strike) return false
  if (prev.isAtm !== next.isAtm) return false
  if (prev.rowIndex !== next.rowIndex) return false
  // Underlying price: only matters for ITM/OTM coloring.
  // Since we quantize to half-step, this rarely changes — but still check.
  if (prev.underlyingPrice !== next.underlyingPrice) return false
  // Symbol / expiry — chart target identifiers
  if (prev.symbol !== next.symbol) return false
  if (prev.expiry !== next.expiry) return false
  // onViewChart: function identity — re-render if changed (useCallback keeps it stable)
  if (prev.onViewChart !== next.onViewChart) return false
  // Moxy state — re-render when momentum signal changes (30s cadence)
  if (prev.callMoxy !== next.callMoxy) {
    const p = prev.callMoxy, n = next.callMoxy
    if (!p || !n) return false
    if (p.warm !== n.warm || p.mom_bull !== n.mom_bull ||
        p.accel_up !== n.accel_up || p.above_zero !== n.above_zero) return false
  }
  if (prev.putMoxy !== next.putMoxy) {
    const p = prev.putMoxy, n = next.putMoxy
    if (!p || !n) return false
    if (p.warm !== n.warm || p.mom_bull !== n.mom_bull ||
        p.accel_up !== n.accel_up || p.above_zero !== n.above_zero) return false
  }
  // Position and order indicators — re-render when activity changes
  if (prev.callPosition !== next.callPosition) return false
  if (prev.putPosition !== next.putPosition) return false
  if (prev.strikeOrders !== next.strikeOrders) return false
  // Call side
  if (prev.call !== next.call) {
    if (!prev.call || !next.call) return false
    if (prev.call.bid !== next.call.bid || prev.call.ask !== next.call.ask ||
        prev.call.delta !== next.call.delta || prev.call.stale !== next.call.stale) return false
  }
  // Put side
  if (prev.put !== next.put) {
    if (!prev.put || !next.put) return false
    if (prev.put.bid !== next.put.bid || prev.put.ask !== next.put.ask ||
        prev.put.delta !== next.put.delta || prev.put.stale !== next.put.stale) return false
  }
  return true
})


/* ═══════════════════════════════════════════════════════════════════
   ChainHealthBanner — single source of truth for chain integrity
   ═══════════════════════════════════════════════════════════════════
   Shows:
     • data_health (live/delayed/stale/frozen)
     • Quote age (max greeks_age_ms across the visible rows)
     • Parity drift — when feed and parity disagree, the user must know
     • Anchor source — when ATM is centered against parity, say so
   Hidden when everything is healthy and the feed is the anchor.
*/
function ChainHealthBanner({ snapshot, atmStrike }: {
  snapshot: DeltaLadderSnapshot
  atmStrike: number | null
}) {
  const health = snapshot.data_health ?? 'live'
  const source = snapshot.underlying_source ?? 'price_feed'
  const drift = snapshot.parity_drift_points
  const parityImplied = snapshot.parity_implied_underlying
  const ageMs = snapshot.max_greeks_age_ms
  const feed = snapshot.underlying_price
  const effective = snapshot.effective_underlying ?? feed

  // Derive strike step from the chain itself (generic — any instrument)
  const strikeStep = useMemo(() => {
    const strikes = [...new Set([
      ...snapshot.calls.map(r => r.strike),
      ...snapshot.puts.map(r => r.strike),
    ])].sort((a, b) => a - b)
    if (strikes.length < 2) return null
    let minGap = Infinity
    for (let i = 0; i < strikes.length - 1; i++) {
      const gap = strikes[i + 1] - strikes[i]
      if (gap > 0 && gap < minGap) minGap = gap
    }
    return minGap === Infinity ? null : minGap
  }, [snapshot.calls, snapshot.puts])

  // Minimum absolute drift that could actually shift ATM by one strike.
  // Below half a strike step, parity vs feed disagreement is pure noise.
  const minDriftFloor = strikeStep != null ? strikeStep * 0.5 : 0

  // Visible only when something is off
  const hasParityWarning = source === 'parity_implied' || (drift != null && feed != null && Math.abs(drift) / feed > 0.0025 && Math.abs(drift) >= minDriftFloor)
  const hasAgeWarning = ageMs != null && ageMs >= 5_000
  const hasCoverageWarning = atmStrike != null && effective != null && Math.abs(atmStrike - effective) > 15
  const hasFrozen = health === 'frozen'

  const hasAnyWarning = hasParityWarning || hasAgeWarning || hasCoverageWarning || hasFrozen

  const palette = (() => {
    if (!hasAnyWarning) return { bg: 'transparent', bd: 'transparent', fg: 'transparent', icon: '' }
    if (health === 'frozen') return { bg: 'rgba(100,116,139,0.12)', bd: 'rgba(100,116,139,0.35)', fg: '#94a3b8', icon: 'ℹ' }
    if (health === 'stale') return { bg: 'rgba(248,113,113,0.10)', bd: 'rgba(248,113,113,0.40)', fg: '#fca5a5', icon: '⚠' }
    if (health === 'delayed') return { bg: 'rgba(251,191,36,0.10)', bd: 'rgba(251,191,36,0.35)', fg: '#fbbf24', icon: 'ℹ' }
    return { bg: 'rgba(125,211,252,0.08)', bd: 'rgba(125,211,252,0.30)', fg: '#7dd3fc', icon: 'ℹ' }
  })()

  const messages: string[] = []
  if (hasFrozen) {
    messages.push(`Market closed — chain frozen at last-known prices around ${atmStrike ?? '—'}.`)
  } else {
    if (source === 'parity_implied' && parityImplied != null && feed != null) {
      messages.push(
        `ES 0DTE options priced against quarterly (${parityImplied.toFixed(0)}) — ` +
        `front-month at ${feed.toFixed(0)}. Chain centered on option-underlying. Normal for ES quarterly.`
      )
    } else if (drift != null && feed != null && Math.abs(drift) / feed > 0.0025 && Math.abs(drift) >= minDriftFloor) {
      messages.push(`Parity drift ${Math.abs(drift).toFixed(1)}pts — feed and chain slightly disagree.`)
    }
    if (hasAgeWarning && ageMs != null) {
      const sec = ageMs / 1000
      messages.push(`Quote age ${sec.toFixed(1)}s.`)
    }
    if (hasCoverageWarning && atmStrike != null && effective != null) {
      messages.push(`Chain off-center: nearest strike ${atmStrike} is ${Math.abs(atmStrike - effective).toFixed(0)}pts from ${effective.toFixed(2)}.`)
    }
  }

  return (
    <div style={{
      padding: '4px 10px',
      background: palette.bg,
      borderBottom: hasAnyWarning ? `1px solid ${palette.bd}` : '1px solid transparent',
      display: 'flex',
      alignItems: 'center',
      gap: 6,
      fontSize: 10,
      fontFamily: MONO,
      color: palette.fg,
      height: 22,
      minHeight: 22,
      opacity: hasAnyWarning ? 1 : 0,
      transition: 'opacity 0.3s ease',
      overflow: 'hidden',
    }}>
      <span>{palette.icon}</span>
      <span>{messages.join(' ')}</span>
    </div>
  )
}

/* ═══════════════════════════════════════════════════════════════════
   ATM Coverage Warning — legacy fallback, kept for snapshots without
   the elite-grade health fields populated yet.
   ═══════════════════════════════════════════════════════════════════ */
function AtmCoverageWarning({ snapshot, atmStrike }: {
  snapshot: DeltaLadderSnapshot
  atmStrike: number | null
}) {
  // If the new banner is going to render, skip this one.
  if (snapshot.data_health || snapshot.underlying_source) return null
  if (!snapshot.underlying_price || atmStrike == null) return null

  const distance = Math.abs(atmStrike - snapshot.underlying_price)
  const strikeStep = 5
  const threshold = strikeStep * 3 // 15 points

  if (distance <= threshold) return null

  const allStale = snapshot.all_stale

  return (
    <div style={{
      padding: '4px 10px',
      background: allStale ? 'rgba(100,116,139,0.08)' : 'rgba(251,191,36,0.08)',
      borderBottom: `1px solid ${allStale ? 'rgba(100,116,139,0.2)' : 'rgba(251,191,36,0.2)'}`,
      display: 'flex',
      alignItems: 'center',
      gap: 6,
      fontSize: 10,
      fontFamily: MONO,
      color: allStale ? '#94a3b8' : '#fbbf24',
    }}>
      <span>{allStale ? 'ℹ' : '⚠'}</span>
      <span>
        {allStale
          ? `Market closed — showing last-known strikes around ${atmStrike}. Chain will recenter on ${snapshot.symbol} ${snapshot.underlying_price.toFixed(2)} when market opens.`
          : `Chain not centered on ATM — nearest strike ${atmStrike} is ${distance.toFixed(0)}pts from ${snapshot.symbol} ${snapshot.underlying_price.toFixed(2)} (underlying). Greeks subscriptions may need recentering.`
        }
      </span>
    </div>
  )
}

/* ═══════════════════════════════════════════════════════════════════
   Main DeltaStrikeGrid component
   ═══════════════════════════════════════════════════════════════════ */
export function DeltaStrikeGrid({ snapshot, onSelectStrike, onViewChart, positions, openOrders }: DeltaStrikeGridProps) {
  const atmRowRef = useRef<HTMLTableRowElement | null>(null)
  const scrollContainerRef = useRef<HTMLDivElement | null>(null)
  const prevAtmStrike = useRef<number | null>(null)
  const prevSymbol = useRef<string | null>(null)

  const rows = useMemo(() => snapshot ? buildUnifiedRows(snapshot) : [], [snapshot])
  const atmStrike = useMemo(() => rows.find((r) => r.isAtm)?.strike ?? null, [rows])

  // ── Mount-age guard: suppress empty-strike error for first 8s ────────────
  // On page refresh the WS needs ~2-4s to connect and deliver a full snapshot.
  // Without this guard, users see "⚠ No option strikes available" for a few
  // seconds on every refresh even when the chain is perfectly healthy.
  // After 8s we show the real error state so genuine problems are surfaced.
  //
  // The timer base is stored in a ref so it can be RESET on instrument switch:
  // when displaySnapshot goes null mid-session (new symbol loading), the 8s
  // grace window restarts — otherwise a user who switches after 30s on the page
  // would see "No option strikes available" instantly on the new instrument
  // because mountedMs is already >> 8000.
  const [mountedMs, setMountedMs] = useState(0)
  const mountT0Ref = useRef(Date.now())
  useEffect(() => {
    const id = setInterval(() => setMountedMs(Date.now() - mountT0Ref.current), 500)
    return () => clearInterval(id)
  }, [])

  // Reset grace window when snapshot transitions non-null → null.
  // This fires every time a new instrument's chain starts loading.
  const prevSnapshotRef = useRef(snapshot)
  useEffect(() => {
    if (snapshot === null && prevSnapshotRef.current !== null) {
      mountT0Ref.current = Date.now()
      setMountedMs(0)
    }
    prevSnapshotRef.current = snapshot
  }, [snapshot])

  // ── Chain Moxy states — per-strike momentum badges (polls every 30s) ──
  // useMoxyStates returns a stable Map that only changes when actual signal
  // values change — preserving ChainRow memo stability on every tick.
  const moxyStates = useMoxyStates(snapshot?.symbol ?? null)

  // ── Position and order lookup maps — keyed by "strike:right" ─────────────
  // Built from the positions/openOrders arrays passed from ManualOrdersPage.
  // Stable reference: only rebuilt when the source arrays change.
  // Matching key: (underlying symbol + strike + right) — no con_id on chain rows.

  type PosInfo = { qty: number; pnl: number | null; entry: number | null; exitPrice: number | null }
  type OrdInfo = { right: 'C' | 'P'; action: 'BUY' | 'SELL'; qty: number; price: number | null }

  const positionMap = useMemo((): Map<string, PosInfo> => {
    const m = new Map<string, PosInfo>()
    if (!positions || !snapshot) return m
    const sym = snapshot.symbol.toUpperCase()
    for (const p of positions) {
      const pSym = (p.symbol ?? p.underlying ?? '').toUpperCase()
      if (pSym && pSym !== sym) continue
      if (p.strike == null) continue
      const right = ((p.right ?? p.option_right ?? '') as string).toUpperCase().charAt(0)
      if (right !== 'C' && right !== 'P') continue
      const key = `${p.strike}:${right}`
      m.set(key, {
        qty:       Math.abs(p.quantity ?? 0),
        pnl:       p.unrealized_pnl_dollars ?? p.pnl_total ?? null,
        entry:     p.entry_price ?? p.entry_per_contract ?? null,
        exitPrice: p.exit_order_price ?? null,
      })
    }
    return m
  }, [positions, snapshot?.symbol])

  const orderMap = useMemo((): Map<string, OrdInfo[]> => {
    const m = new Map<string, OrdInfo[]>()
    if (!openOrders || !snapshot) return m
    const sym = snapshot.symbol.toUpperCase()
    for (const o of openOrders) {
      if (o.strike == null) continue
      const oSym = (o.symbol ?? o.underlying ?? '').toUpperCase()
      if (oSym && oSym !== sym) continue
      const right = ((o.right ?? '') as string).toUpperCase().charAt(0) as 'C' | 'P'
      if (right !== 'C' && right !== 'P') continue
      const action = ((o.action ?? '') as string).toUpperCase() as 'BUY' | 'SELL'
      if (action !== 'BUY' && action !== 'SELL') continue
      const qty = Math.max(0, (o.qty ?? o.quantity ?? 0) - (o.filled_qty ?? 0))
      if (qty <= 0) continue
      const key = `${o.strike}:${right}`
      const price = o.limit_price ?? o.lmt_price ?? null
      const existing = m.get(key) ?? []
      existing.push({ right, action, qty, price })
      m.set(key, existing)
    }
    return m
  }, [openOrders, snapshot?.symbol])

  // ── Anti-flicker: quantize underlying price to nearest half-strike-step ──
  // Raw underlying ticks every ~100ms (e.g. 75.61 → 75.62 → 75.63), and is
  // passed to every ChainRow as `underlyingPrice` for ITM/OTM coloring.
  // Since memo(ChainRow) does shallow prop comparison, changing underlyingPrice
  // on every tick invalidates ALL rows simultaneously → flicker.
  //
  // Fix: quantize to the nearest half-step of the chain's strike spacing.
  // ITM/OTM classification only changes at strike boundaries, so rounding to
  // half a step preserves correctness while eliminating 90%+ of re-renders.
  const quantizedUnderlying = useMemo(() => {
    if (!snapshot) return null
    const raw = snapshot.effective_underlying ?? snapshot.underlying_price
    if (raw == null) return null
    // Derive strike step from visible rows
    const strikes = rows.map(r => r.strike)
    if (strikes.length < 2) return raw
    const step = strikes[1] - strikes[0] // rows are sorted by strike
    if (step <= 0) return raw
    // Quantize to half-step (e.g. $1 strikes → round to nearest $0.50)
    const halfStep = step / 2
    return Math.round(raw / halfStep) * halfStep
  }, [snapshot?.effective_underlying, snapshot?.underlying_price, rows])

  // Manually center ATM row within the scroll container.
  // scrollIntoView({ block: 'center' }) centers relative to the viewport,
  // not the overflow container — so we compute scrollTop directly.
  const centerAtm = useCallback((instant: boolean) => {
    const row = atmRowRef.current
    const container = scrollContainerRef.current
    if (!row || !container) return
    // Wait for container to have actual height (flex layout must be resolved)
    if (container.clientHeight < 50) return // layout not ready yet
    const rowTop = row.offsetTop
    const rowHeight = row.offsetHeight
    const containerHeight = container.clientHeight
    const target = rowTop - containerHeight / 2 + rowHeight / 2
    if (target < 0) return // layout not ready yet
    container.scrollTo({ top: Math.max(0, target), behavior: instant ? 'instant' : 'smooth' })
  }, [])

  // Scroll ATM into center whenever:
  //  • ATM strike first appears (null → value)
  //  • ATM strike changes (recentering after underlying moves)
  //  • Symbol changes
  //
  // Use 'instant' for the first centering and on symbol change so the page
  // doesn't smooth-scroll on every load.  After that, recentering on ATM
  // changes during a session is also instant — repeatedly running a 300 ms
  // smooth scroll mid-update is what users perceive as "flickering".
  useEffect(() => {
    if (atmStrike == null || !snapshot?.symbol) return

    const symbolChanged = prevSymbol.current !== snapshot.symbol
    const atmChanged = prevAtmStrike.current !== atmStrike
    const firstRender = prevAtmStrike.current === null

    if (symbolChanged || atmChanged) {
      prevSymbol.current = snapshot.symbol
      prevAtmStrike.current = atmStrike
      // Only smooth-scroll on the very first frame of a session — every
      // subsequent recentering uses 'instant' so there's no animation churn
      // when the underlying ticks across a strike boundary.
      const useInstant = symbolChanged || firstRender ? false : true
      // Double-tap centering: first attempt after rows render (100ms),
      // second attempt after any layout reflows settle (400ms).
      // This ensures ATM is centered even when container height is
      // computed late (e.g., flex layout settling, font loading).
      let rafId1: number, rafId2: number
      const timerId1 = setTimeout(() => {
        rafId1 = requestAnimationFrame(() => centerAtm(true))
      }, 100)
      const timerId2 = setTimeout(() => {
        rafId2 = requestAnimationFrame(() => centerAtm(useInstant))
      }, 400)
      return () => {
        clearTimeout(timerId1)
        clearTimeout(timerId2)
        cancelAnimationFrame(rafId1)
        cancelAnimationFrame(rafId2)
      }
    }
  }, [snapshot?.symbol, atmStrike, centerAtm])

  // Chart pre-warm of /health/option-bars-full for delta 0.10–0.70 strikes
  // (see useOptionBarsPrewarm for the rationale and scheduling).
  useOptionBarsPrewarm(snapshot)

  if (!snapshot) {
    return (
      <div className="panel-dense" style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
        <div className="panel-dense-header">
          <h3>OPTION CHAIN</h3>
        </div>
        <div className="panel-dense-body" style={{
          color: '#8ea0b8', fontSize: 12, padding: 24,
          textAlign: 'center', fontFamily: MONO,
        }}>
          <div style={{ marginBottom: 8 }}>Waiting for greeks data...</div>
          <div style={{ fontSize: 10, color: '#64748b' }}>
            If this persists, check that the preferred instrument is set correctly in Config → Options.
          </div>
        </div>
      </div>
    )
  }

  if (rows.length === 0) {
    // Within the first 8s of mounting, show a loading skeleton instead of the
    // "No option strikes" error panel. The WS needs 2-4s to connect and push
    // the first full snapshot — showing an error that fast is a false alarm.
    if (mountedMs < 8000) {
      return (
        <div className="panel-dense" style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
          <div className="panel-dense-header">
            <h3>OPTION CHAIN</h3>
            {snapshot?.symbol && (
              <span style={{ fontFamily: MONO, fontSize: 11, color: '#7dd3fc', fontWeight: 700, marginLeft: 'auto' }}>
                {snapshot.symbol}
              </span>
            )}
          </div>
          <div className="panel-dense-body" style={{
            color: '#64748b', fontSize: 11, padding: 24,
            textAlign: 'center', fontFamily: MONO,
          }}>
            <div style={{ marginBottom: 6, color: '#94a3b8' }}>⟳ Loading option chain…</div>
            <div style={{ fontSize: 10, color: '#475569' }}>
              Connecting to greeks stream — takes 2–5s on page load.
            </div>
          </div>
        </div>
      )
    }

    return (
      <div className="panel-dense" style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
        <div className="panel-dense-header" style={{ justifyContent: 'space-between', flexShrink: 0 }}>
          <h3>OPTION CHAIN</h3>
          {snapshot.underlying_price != null && (
            <span style={{ fontFamily: MONO, fontSize: 11, color: '#7dd3fc', fontWeight: 700 }}>
              {snapshot.symbol} {snapshot.underlying_price.toFixed(2)}
            </span>
          )}
        </div>
        <div className="panel-dense-body" style={{
          color: '#fbbf24', fontSize: 11, padding: 20,
          textAlign: 'center', fontFamily: MONO,
        }}>
          <div style={{ marginBottom: 6 }}>⚠ No option strikes available for {snapshot.symbol}</div>
          {/*
            This used to assert "Greeks data is loading — 20-30 seconds", which is
            ONE of the causes and was stated as if it were the only one. On
            2026-08-27 the real cause was that the greeks/chains DATA BROKER could
            not authenticate at all (Tastytrade retired password login, HTTP 400
            missing_request_token). The chain was permanently empty under a message
            that promised it would fill in half a minute, so the operator had no
            reason to look at the broker.

            An empty chain has three distinct causes and only the operator can see
            which, so name all three and where to check, rather than guessing one.
          */}
          <div style={{ fontSize: 10, color: '#8ea0b8', lineHeight: 1.6, textAlign: 'left', maxWidth: 520, margin: '0 auto' }}>
            <div style={{ marginBottom: 4 }}>An empty chain has three causes. Check them in this order:</div>
            <div>1. <b>Greeks data broker not connected</b> — Health → SYSTEM → Greeks streaming.
              If it reads 0 and stays 0, the data broker failed to authenticate. Check
              <code style={{ margin: '0 4px' }}>logs/main.log</code> for a connection error; a login failure is
              permanent and will not clear on its own.</div>
            <div>2. <b>Still warming up</b> — normal for 20–30s after startup or an instrument switch.
              Only applies if Greeks streaming is climbing.</div>
            <div>3. <b>Wrong instrument</b> — confirm {snapshot.symbol} is the preferred instrument in Config → Options.</div>
          </div>
        </div>
      </div>
    )
  }

  // Count how many strikes are above/below underlying.
  // Use the *effective* underlying so the count makes sense even when the
  // feed is stale and we're centering against parity.
  const anchor = snapshot.effective_underlying ?? snapshot.underlying_price
  const strikesAbove = anchor != null
    ? rows.filter((r) => r.strike > anchor).length : 0
  const strikesBelow = anchor != null
    ? rows.filter((r) => r.strike < anchor).length : 0

  // Health pill colors
  const health = snapshot.data_health ?? 'live'
  const healthPalette: Record<string, { bg: string, fg: string, bd: string, label: string }> = {
    live:    { bg: 'rgba(74,222,128,0.12)', fg: '#86efac', bd: 'rgba(74,222,128,0.35)', label: 'LIVE' },
    delayed: { bg: 'rgba(251,191,36,0.12)', fg: '#fbbf24', bd: 'rgba(251,191,36,0.35)', label: 'DELAYED' },
    stale:   { bg: 'rgba(248,113,113,0.12)', fg: '#fca5a5', bd: 'rgba(248,113,113,0.40)', label: 'STALE' },
    frozen:  { bg: 'rgba(100,116,139,0.12)', fg: '#94a3b8', bd: 'rgba(100,116,139,0.35)', label: 'FROZEN' },
  }
  const hp = healthPalette[health]
  const showFeedDisagreement = snapshot.underlying_source === 'parity_implied' &&
    snapshot.parity_implied_underlying != null

  return (
    <div className="panel-dense" style={{
      display: 'flex', flexDirection: 'column', height: '100%',
      flex: 1, minHeight: 0, overflow: 'hidden',
    }}>
      <div className="panel-dense-header" style={{ justifyContent: 'space-between', flexShrink: 0 }}>
        <h3>OPTION CHAIN</h3>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span style={{
            fontFamily: MONO, fontSize: 9, color: '#64748b',
          }}>
            {rows.length} strikes ({strikesBelow}↓ {strikesAbove}↑)
          </span>
          {/* Chain expiry — shows which expiry is loaded (diagnostic) */}
          {snapshot.chain_expiry && (
            <span style={{
              fontFamily: MONO, fontSize: 9, color: '#94a3b8',
              padding: '1px 4px', borderRadius: 3,
              background: 'rgba(148,163,184,0.08)',
              border: '1px solid rgba(148,163,184,0.15)',
            }}>
              {snapshot.chain_expiry.replace(/(\d{4})(\d{2})(\d{2})/, '$2/$3')}
            </span>
          )}
          {/* Health pill — single source of truth for data freshness */}
          <span title={
            (snapshot.max_greeks_age_ms != null
              ? `Quote age: ${(snapshot.max_greeks_age_ms / 1000).toFixed(1)}s. `
              : '') +
            (snapshot.parity_drift_points != null
              ? `Parity drift: ${Math.abs(snapshot.parity_drift_points).toFixed(1)}pts.`
              : '')
          } style={{
            fontFamily: MONO, fontSize: 9, fontWeight: 800,
            padding: '1px 6px', borderRadius: 3,
            background: hp.bg, color: hp.fg, border: `1px solid ${hp.bd}`,
            letterSpacing: '0.5px',
          }}>{hp.label}</span>
          {atmStrike != null && (
            <button
              onClick={() => centerAtm(false)}
              title="Re-center on ATM"
              style={{
                background: 'rgba(210,177,95,0.12)',
                border: '1px solid rgba(210,177,95,0.35)',
                borderRadius: 3,
                color: '#e2c87a',
                fontFamily: MONO,
                fontSize: 9,
                fontWeight: 700,
                padding: '1px 6px',
                cursor: 'pointer',
                letterSpacing: '0.5px',
                lineHeight: '16px',
              }}
            >
              ⊙ ATM
            </button>
          )}
          {anchor != null && (
            <span style={{ fontFamily: MONO, fontSize: 11, color: '#7dd3fc', fontWeight: 700 }}>
              {snapshot.symbol} {anchor.toFixed(2)}
              {showFeedDisagreement && snapshot.underlying_price != null && (
                <span style={{
                  fontSize: 8, color: '#fbbf24', marginLeft: 4, fontWeight: 600,
                }}
                  title={`Live feed shows ${snapshot.underlying_price.toFixed(2)} but the option chain implies ${snapshot.parity_implied_underlying?.toFixed(2)}. Centering on parity.`}
                >
                  (feed {snapshot.underlying_price.toFixed(2)})
                </span>
              )}
            </span>
          )}
        </div>
      </div>

      <ChainHealthBanner snapshot={snapshot} atmStrike={atmStrike} />
      <AtmCoverageWarning snapshot={snapshot} atmStrike={atmStrike} />

      <div ref={scrollContainerRef} style={{ overflowY: 'auto', overflowX: 'hidden', flex: 1, minHeight: 0 }}>
        <table style={{ width: '100%', borderCollapse: 'collapse', tableLayout: 'fixed' }}>
          <colgroup>
            {/* Calls: Δ  Bid  Ask */}
            <col style={{ width: '7%' }} />
            <col style={{ width: '13%' }} />
            <col style={{ width: '13%' }} />
            {/* Strike */}
            <col style={{ width: '12%' }} />
            {/* Puts: Bid  Ask  Δ */}
            <col style={{ width: '13%' }} />
            <col style={{ width: '13%' }} />
            <col style={{ width: '7%' }} />
          </colgroup>
          <thead style={{ position: 'sticky', top: 0, zIndex: 10, background: '#080f1c' }}>
            <tr>
              <th colSpan={3} style={{
                ...hdr, textAlign: 'center', color: '#6ee7b7',
                background: 'rgba(74,222,128,0.06)',
                borderBottom: '2px solid rgba(74,222,128,0.35)',
                fontSize: 9, letterSpacing: '1.5px', fontWeight: 800,
              }}>CALLS</th>
              <th style={{
                ...hdr, textAlign: 'center', background: 'rgba(210,177,95,0.08)',
                borderBottom: '2px solid rgba(210,177,95,0.4)',
                fontSize: 9, letterSpacing: '1.5px', fontWeight: 800,
                color: '#c9a84c',
              }}>STRIKE</th>
              <th colSpan={3} style={{
                ...hdr, textAlign: 'center', color: '#fca5a5',
                background: 'rgba(248,113,113,0.06)',
                borderBottom: '2px solid rgba(248,113,113,0.35)',
                fontSize: 9, letterSpacing: '1.5px', fontWeight: 800,
              }}>PUTS</th>
            </tr>
            <tr>
              <th style={{ ...hdr, textAlign: 'center', color: '#6ee7b7', background: 'rgba(74,222,128,0.02)' }}>Δ</th>
              <th style={{ ...hdr, color: '#94a3b8', background: 'rgba(74,222,128,0.02)' }}>Bid</th>
              <th style={{ ...hdr, color: '#94a3b8', background: 'rgba(248,113,113,0.02)' }}>Ask</th>
              <th style={{ ...hdr, textAlign: 'center', background: 'rgba(210,177,95,0.04)' }}></th>
              <th style={{ ...hdr, color: '#94a3b8', background: 'rgba(74,222,128,0.02)' }}>Bid</th>
              <th style={{ ...hdr, color: '#94a3b8', background: 'rgba(248,113,113,0.02)' }}>Ask</th>
              <th style={{ ...hdr, textAlign: 'center', color: '#fca5a5', background: 'rgba(248,113,113,0.02)' }}>Δ</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r, idx) => (
              <ChainRow
                key={r.strike}
                strike={r.strike}
                call={r.call}
                put={r.put}
                isAtm={r.isAtm}
                underlyingPrice={quantizedUnderlying}
                rowIndex={idx}
                onSelect={onSelectStrike}
                atmRef={atmRowRef}
                onViewChart={onViewChart}
                symbol={snapshot.symbol}
                expiry={snapshot.chain_expiry ?? ''}
                callMoxy={moxyStates.get(`${r.strike}:C`)}
                putMoxy={moxyStates.get(`${r.strike}:P`)}
                callPosition={positionMap.get(`${r.strike}:C`) ?? null}
                putPosition={positionMap.get(`${r.strike}:P`) ?? null}
                strikeOrders={[
                  ...(orderMap.get(`${r.strike}:C`) ?? []),
                  ...(orderMap.get(`${r.strike}:P`) ?? []),
                ].filter(Boolean).length > 0
                  ? [
                      ...(orderMap.get(`${r.strike}:C`) ?? []),
                      ...(orderMap.get(`${r.strike}:P`) ?? []),
                    ]
                  : null}
              />
            ))}
          </tbody>
        </table>
      </div>
    </div>
  )
}
