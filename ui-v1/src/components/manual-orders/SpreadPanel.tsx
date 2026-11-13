/**
 * SpreadPanel — Elite-grade 0DTE multi-leg strategy builder.
 *
 * @product Intellect Fin Lab
 *
 * Elite UX matching ScalpPanel:
 *  • Strategy tabs → Direction + Big strike
 *  • Delta presets → Width presets (spreads only)
 *  • Three price cards: CHAIN → CREDIT/DEBIT → TARGET
 *  • Capital + QTY with auto-calc + cost bar
 *  • Profit target presets + editable % and $ inputs
 *  • BIG submit button — ALWAYS visible, never hidden
 *
 * Key behaviors:
 *  • Capital change → auto QTY recalculation
 *  • Credit change → auto QTY recalculation
 *  • Width change → auto credit recalculation → auto QTY
 *  • Delta change → auto strike resolution → auto credit → auto QTY
 *  • Profit % change → auto target price + dollar calculation
 *  • All strategies work: Credit Spread, Iron Condor, Straddle, Strangle
 */

import { useState, useEffect, useMemo, useCallback, useRef } from 'react'
import type { DeltaLadderSnapshot, DeltaLadderRow } from '../../types/manual-orders'
import type { SpreadStrategy, ResolvedLeg } from '../../types/spread-orders'
import { submitSpreadQuickOrder } from '../../services/spreadOrdersApi'
import { tradeSounds } from '../../utils/tradeSounds'
import { getMultiplier } from '../../utils/instruments'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"
const DELTA_PRESETS = [0.10, 0.20, 0.30, 0.40, 0.50]
const WIDTH_PRESETS = [3, 5, 7, 10]
const PROFIT_PRESETS = [5, 10, 15, 25, 40, 50]

interface SpreadPanelProps {
  snapshot: DeltaLadderSnapshot | null
  symbol: string
  disabled: boolean
  quickMode: boolean
  selectedBroker?: string
}

// ── Helpers ──────────────────────────────────────────────────────────────────

function findClosestDelta(rows: DeltaLadderRow[], target: number): DeltaLadderRow | null {
  // First try: rows with real delta values
  const withDelta = rows.filter(r => r.delta != null && r.delta !== 0)
  if (withDelta.length) {
    return withDelta.reduce((best, r) =>
      Math.abs(Math.abs(r.delta!) - target) < Math.abs(Math.abs(best.delta!) - target) ? r : best)
  }
  // Fallback: use delta_target field (precomputed by backend) — always available
  const withTarget = rows.filter(r => r.delta_target != null && r.delta_target !== 0)
  if (withTarget.length) {
    return withTarget.reduce((best, r) =>
      Math.abs(Math.abs(r.delta_target) - target) < Math.abs(Math.abs(best.delta_target) - target) ? r : best)
  }
  // Last resort: just pick by index position (roughly maps to delta)
  if (rows.length === 0) return null
  const idx = Math.min(Math.floor(rows.length * target), rows.length - 1)
  return rows[idx]
}

function detectStep(rows: DeltaLadderRow[]): number {
  const s = [...new Set(rows.map(r => r.strike))].sort((a, b) => a - b)
  if (s.length < 2) return 5
  let m = Infinity
  for (let i = 0; i < s.length - 1; i++) { const g = s[i + 1] - s[i]; if (g > 0 && g < m) m = g }
  return m === Infinity ? 5 : m
}

function findRow(rows: DeltaLadderRow[], strike: number): DeltaLadderRow | null {
  return rows.find(r => Math.abs(r.strike - strike) < 0.01) ?? null
}

function useFlash(value: number | null | undefined): string | null {
  const prev = useRef(value)
  const [flash, setFlash] = useState<string | null>(null)
  useEffect(() => {
    if (value != null && prev.current != null && value !== prev.current) {
      setFlash(value > prev.current ? '#4ade80' : '#f87171')
      const t = setTimeout(() => setFlash(null), 250)
      prev.current = value
      return () => clearTimeout(t)
    }
    prev.current = value
  }, [value])
  return flash
}

export function SpreadPanel({ snapshot, symbol, disabled, quickMode, selectedBroker = 'ibkr' }: SpreadPanelProps) {
  // ══ STATE ══════════════════════════════════════════════════════════════════
  const [strategy, setStrategy] = useState<SpreadStrategy>('credit_spread')
  const [direction, setDirection] = useState<'C' | 'P'>('P')
  const [targetDelta, setTargetDelta] = useState(0.30)
  const [width, setWidth] = useState(5)
  const [capital, setCapital] = useState<string>(() => {
    try { return localStorage.getItem('intellect_spread_capital') || '5000' } catch { return '5000' }
  })
  const [qtyMode, setQtyMode] = useState<'auto' | 'manual'>('auto')
  const [manualQty, setManualQty] = useState(1)
  const [overrideCredit, setOverrideCredit] = useState<number | null>(null)
  const [profitPct, setProfitPct] = useState(25)
  const [customProfitPct, setCustomProfitPct] = useState<string>('25')
  const [orderType, setOrderType] = useState<'limit' | 'market'>('limit')
  const [submitting, setSubmitting] = useState(false)
  const [toast, setToast] = useState<{ msg: string; tone: 'ok' | 'err' } | null>(null)

  const capitalNum = parseFloat(capital) || 0
  const multiplier = getMultiplier(symbol)
  const isDebit = strategy === 'straddle' || strategy === 'strangle'
  const showWidth = strategy === 'credit_spread' || strategy === 'iron_condor'

  // Persist capital
  useEffect(() => { try { localStorage.setItem('intellect_spread_capital', capital) } catch {} }, [capital])
  // Toast auto-dismiss
  useEffect(() => { if (!toast) return; const t = setTimeout(() => setToast(null), 4000); return () => clearTimeout(t) }, [toast])
  // Reset override only when strategy or direction changes (NOT on delta/width)
  // User manually entered credit should persist through delta/width adjustments
  useEffect(() => { setOverrideCredit(null) }, [strategy, direction])
  // Sync custom profit input
  useEffect(() => { setCustomProfitPct(String(profitPct)) }, [profitPct])

  // ══ RESOLVE LEGS ═══════════════════════════════════════════════════════════
  const resolved = useMemo(() => {
    if (!snapshot) return null
    const calls = snapshot.calls || [], puts = snapshot.puts || []
    const underlying = snapshot.effective_underlying ?? snapshot.underlying_price
    if (!calls.length && !puts.length) return null
    if (!underlying) return null
    const step = detectStep(puts.length ? puts : calls)

    if (strategy === 'straddle') {
      const allStrikes = [...new Set([...calls.map(r => r.strike), ...puts.map(r => r.strike)])].sort((a, b) => a - b)
      if (!allStrikes.length) return null
      const atm = allStrikes.reduce((b, s) => Math.abs(s - underlying) < Math.abs(b - underlying) ? s : b, allStrikes[0])
      const c = findRow(calls, atm), p = findRow(puts, atm)
      if (!c && !p) return null
      return { legs: [
        { strike: atm, right: 'C' as const, action: 'BUY' as const, delta: c?.delta ?? null, bid: c?.bid ?? null, ask: c?.ask ?? null, mid: c?.mid ?? null },
        { strike: atm, right: 'P' as const, action: 'BUY' as const, delta: p?.delta ?? null, bid: p?.bid ?? null, ask: p?.ask ?? null, mid: p?.mid ?? null },
      ], step }
    }

    if (strategy === 'strangle') {
      const cr = findClosestDelta(calls, targetDelta), pr = findClosestDelta(puts, targetDelta)
      if (!cr && !pr) return null
      const legs: ResolvedLeg[] = []
      if (cr) legs.push({ strike: cr.strike, right: 'C', action: 'BUY', delta: cr.delta, bid: cr.bid, ask: cr.ask, mid: cr.mid })
      if (pr) legs.push({ strike: pr.strike, right: 'P', action: 'BUY', delta: pr.delta, bid: pr.bid, ask: pr.ask, mid: pr.mid })
      if (legs.length < 2) return null
      return { legs, step }
    }

    const resolveSide = (rows: DeltaLadderRow[], dir: 'P' | 'C') => {
      if (!rows.length) return null
      const sr = findClosestDelta(rows, targetDelta)
      if (!sr) return null
      const longStrike = dir === 'P' ? sr.strike - width * step : sr.strike + width * step
      let lr = findRow(rows, longStrike)
      // Fallback: if exact long strike not in chain, find widest available
      if (!lr) {
        const otm = dir === 'P'
          ? rows.filter(r => r.strike < sr.strike).sort((a, b) => a.strike - b.strike)
          : rows.filter(r => r.strike > sr.strike).sort((a, b) => b.strike - a.strike)
        if (otm.length > 0) lr = otm[0]  // Widest available OTM strike
      }
      if (!lr) return null
      return [
        { strike: sr.strike, right: dir, action: 'SELL' as const, delta: sr.delta, bid: sr.bid, ask: sr.ask, mid: sr.mid },
        { strike: lr.strike, right: dir, action: 'BUY' as const, delta: lr.delta, bid: lr.bid, ask: lr.ask, mid: lr.mid },
      ] as ResolvedLeg[]
    }

    if (strategy === 'iron_condor') {
      const ps = resolveSide(puts, 'P'), cs = resolveSide(calls, 'C')
      if (!ps && !cs) return null
      const legs = [...(ps || []), ...(cs || [])]
      if (legs.length < 4) return null
      return { legs, step }
    }

    // Credit spread
    const rows = direction === 'P' ? puts : calls
    const side = resolveSide(rows, direction)
    if (!side) return null
    return { legs: side, step }
  }, [snapshot, strategy, direction, targetDelta, width])

  // ══ PRICE CALCULATIONS ════════════════════════════════════════════════════
  const chainCredit = useMemo(() => {
    if (!resolved) return null
    const { legs } = resolved
    if (isDebit) {
      // Straddle/Strangle: total cost = sum of mid (or ask, or bid as fallback)
      const total = legs.reduce((s, l) => s + (l.mid ?? l.ask ?? l.bid ?? 0), 0)
      return total > 0 ? total : null
    }
    // Credit spread / IC: net credit = short price - long price
    const shorts = legs.filter(l => l.action === 'SELL')
    const longs = legs.filter(l => l.action === 'BUY')
    const shortTotal = shorts.reduce((s, l) => s + (l.mid ?? l.bid ?? l.ask ?? 0), 0)
    const longTotal = longs.reduce((s, l) => s + (l.mid ?? l.ask ?? l.bid ?? 0), 0)
    // If any leg has no pricing at all, can't calculate
    if (shorts.some(l => (l.mid ?? l.bid ?? l.ask ?? 0) === 0)) return null
    if (longs.some(l => (l.mid ?? l.ask ?? l.bid ?? 0) === 0)) return null
    const net = shortTotal - longTotal
    return net > 0 ? net : null
  }, [resolved, isDebit])

  const credit = overrideCredit ?? chainCredit ?? 0
  const creditFlash = useFlash(chainCredit)

  // Width in dollars (per-side for IC, full for credit spread)
  const widthDollars = useMemo(() => {
    if (!resolved || isDebit) return 0
    const { legs, step } = resolved
    if (strategy === 'iron_condor') {
      // IC: use put-side width (short put - long put)
      const putLegs = legs.filter(l => l.right === 'P')
      if (putLegs.length >= 2) {
        const putStrikes = putLegs.map(l => l.strike).sort((a, b) => a - b)
        return putStrikes[putStrikes.length - 1] - putStrikes[0]
      }
      return width * step
    }
    // Credit spread: distance between short and long
    const strikes = legs.map(l => l.strike).sort((a, b) => a - b)
    if (strikes.length >= 2) return strikes[strikes.length - 1] - strikes[0]
    return width * step
  }, [resolved, isDebit, width, strategy])

  // ══ AUTO QTY — recalculates when capital, credit, or width changes ═══════
  const autoQty = useMemo(() => {
    if (capitalNum <= 0) return 1
    if (isDebit) {
      // Debit strategies: cost per contract = debit × multiplier
      const costPer = credit * multiplier
      if (costPer <= 0) return 1
      return Math.max(1, Math.floor(capitalNum / costPer))
    }
    // Credit strategies: max loss per spread = (width$ × multiplier) - (credit × multiplier)
    const maxLossPer = (widthDollars * multiplier) - (credit * multiplier)
    if (maxLossPer <= 0) return 1
    return Math.max(1, Math.floor(capitalNum / maxLossPer))
  }, [credit, capitalNum, multiplier, isDebit, widthDollars])

  const qty = qtyMode === 'auto' ? autoQty : manualQty

  // Costs & profits
  const maxLoss = isDebit ? credit * multiplier * qty : Math.max(0, ((widthDollars * multiplier) - (credit * multiplier)) * qty)
  const maxProfit = isDebit ? 0 : credit * multiplier * qty  // For debit, profit is unlimited (sort of)
  const profitDollars = isDebit
    ? Math.round(credit * multiplier * qty * profitPct / 100)  // Debit: profit = % of debit paid
    : Math.round(credit * multiplier * qty * profitPct / 100)  // Credit: profit = % of credit received
  const costPct = capitalNum > 0 ? Math.min(100, Math.round(maxLoss / capitalNum * 100)) : 0

  // Target close price
  const targetClosePrice = isDebit
    ? parseFloat((credit * (1 + profitPct / 100)).toFixed(2))
    : parseFloat((credit * (1 - profitPct / 100)).toFixed(2))

  // Resolved strike display
  const shortLeg = resolved?.legs.find(l => l.action === 'SELL')
  const resolvedStrike = shortLeg?.strike ?? resolved?.legs[0]?.strike ?? null
  const resolvedDelta = shortLeg?.delta ?? shortLeg?.delta ?? resolved?.legs[0]?.delta ?? null

  // Guard: futures on non-IBKR
  const isFuturesSymbol = ['ES', 'NQ', 'MES', 'MNQ', 'RTY', 'YM'].includes(symbol.toUpperCase())
  const brokerBlocked = selectedBroker !== 'ibkr' && isFuturesSymbol

  // Can trade?
  const canTrade = resolved != null && (orderType === 'market' || credit > 0) && !disabled && !brokerBlocked && !submitting

  // ══ SUBMIT ═════════════════════════════════════════════════════════════════
  const handleSubmit = useCallback(async () => {
    if (!resolved || !canTrade) return
    setSubmitting(true); setToast(null)
    try {
      const { legs } = resolved
      const payload: any = {
        symbol, strategy_type: strategy,
        direction: strategy === 'iron_condor' ? 'BOTH' : strategy === 'straddle' ? 'STRADDLE' : strategy === 'strangle' ? 'STRANGLE' : direction === 'P' ? 'PUT' : 'CALL',
        quantity: qty, limit_price: orderType === 'market' ? 0 : (isDebit ? -credit : credit),
        order_type: orderType, price_mode: orderType === 'market' ? 'market' : 'mid', take_profit_pct: profitPct, stop_loss_pct: 100,
        broker: selectedBroker,
      }
      if (strategy === 'straddle') payload.straddle_strike = legs[0].strike
      else if (strategy === 'strangle') { payload.strangle_call_strike = legs.find(l => l.right === 'C')?.strike; payload.strangle_put_strike = legs.find(l => l.right === 'P')?.strike }
      else if (strategy === 'iron_condor') { payload.short_strike = legs.find(l => l.right === 'P' && l.action === 'SELL')?.strike; payload.long_strike = legs.find(l => l.right === 'P' && l.action === 'BUY')?.strike; payload.call_short_strike = legs.find(l => l.right === 'C' && l.action === 'SELL')?.strike; payload.call_long_strike = legs.find(l => l.right === 'C' && l.action === 'BUY')?.strike }
      else { payload.short_strike = legs.find(l => l.action === 'SELL')?.strike; payload.long_strike = legs.find(l => l.action === 'BUY')?.strike }

      const result = await submitSpreadQuickOrder(payload)
      if (result.status === 'submitted') {
        tradeSounds.submitted?.()
        setToast({ msg: `✓ ${result.trade_id} · ${selectedBroker.toUpperCase()} · ${result.latency_ms?.toFixed(0) ?? '?'}ms${result.simulated ? ' [SIM]' : ''}`, tone: 'ok' })
        // Navigate to Spread Manager after 1.2s so user can see the confirmation
        // then immediately see the working order appear on the dedicated page
        setTimeout(() => {
          window.location.hash = 'spread-manager'
        }, 1200)
      } else {
        tradeSounds.rejected?.()
        setToast({ msg: `✗ ${result.message || result.status || 'Failed'}`, tone: 'err' })
      }
    } catch (err: any) {
      tradeSounds.rejected?.()
      setToast({ msg: `✗ ${err?.message || 'Network error'}`, tone: 'err' })
    }
    finally { setSubmitting(false) }
  }, [resolved, canTrade, credit, strategy, direction, symbol, qty, profitPct, isDebit, selectedBroker, orderType])

  // ══ RENDER ═════════════════════════════════════════════════════════════════
  const strategyColor = strategy === 'credit_spread'
    ? (direction === 'P' ? '#ef4444' : '#4ade80')
    : strategy === 'iron_condor' ? '#a78bfa'
    : strategy === 'straddle' ? '#60a5fa' : '#22d3ee'

  const dirLabel = strategy === 'iron_condor' ? 'IC' : strategy === 'straddle' ? 'STRADDLE' : strategy === 'strangle' ? 'STRANGLE' : direction === 'P' ? 'PUT' : 'CALL'

  return (
    <div style={{ display: 'flex', flexDirection: 'column', fontFamily: MONO, minHeight: 0, flex: 1, gap: 3 }}>

      {/* ═══ STRATEGY TABS ══════════════════════════════════════════════════ */}
      <div style={{ display: 'flex', border: '1px solid rgba(100,116,139,0.3)', borderRadius: 6, overflow: 'hidden', flexShrink: 0 }}>
        {(['credit_spread', 'iron_condor', 'straddle', 'strangle'] as SpreadStrategy[]).map(s => {
          const lbl: Record<SpreadStrategy, string> = { credit_spread: 'Spread', iron_condor: 'IC', straddle: 'Straddle', strangle: 'Strangle' }
          const clr: Record<SpreadStrategy, string> = { credit_spread: '#f59e0b', iron_condor: '#a78bfa', straddle: '#60a5fa', strangle: '#22d3ee' }
          const a = strategy === s
          return <button key={s} onClick={() => setStrategy(s)} style={{
            flex: 1, padding: '6px 0', border: 'none', borderRight: '1px solid rgba(100,116,139,0.12)',
            background: a ? `${clr[s]}12` : 'rgba(15,23,42,0.7)',
            color: a ? clr[s] : '#475569',
            fontWeight: a ? 900 : 600, fontSize: 10, fontFamily: MONO, cursor: 'pointer',
            borderBottom: a ? `2px solid ${clr[s]}` : '2px solid transparent',
          }}>{lbl[s]}</button>
        })}
      </div>

      {/* ═══ DIRECTION + STRIKE ═════════════════════════════════════════════ */}
      <div style={{
        display: 'flex', alignItems: 'center', gap: 8, padding: '6px 10px',
        borderRadius: 6, border: `1px solid ${strategyColor}25`,
        background: `linear-gradient(135deg, ${strategyColor}06, rgba(15,23,42,0.8))`,
      }}>
        {strategy === 'credit_spread' ? (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
            <button onClick={() => setDirection('C')} style={{
              padding: '4px 12px', borderRadius: 4,
              border: direction === 'C' ? '1.5px solid rgba(74,222,128,0.7)' : '1px solid rgba(100,116,139,0.2)',
              background: direction === 'C' ? 'rgba(74,222,128,0.12)' : 'transparent',
              color: direction === 'C' ? '#4ade80' : '#475569', fontWeight: 800, fontSize: 11, fontFamily: MONO, cursor: 'pointer',
            }}>CALL</button>
            <button onClick={() => setDirection('P')} style={{
              padding: '4px 12px', borderRadius: 4,
              border: direction === 'P' ? '1.5px solid rgba(239,68,68,0.7)' : '1px solid rgba(100,116,139,0.2)',
              background: direction === 'P' ? 'rgba(239,68,68,0.12)' : 'transparent',
              color: direction === 'P' ? '#ef4444' : '#475569', fontWeight: 800, fontSize: 11, fontFamily: MONO, cursor: 'pointer',
            }}>PUT</button>
          </div>
        ) : (
          <div style={{ fontSize: 12, fontWeight: 900, color: strategyColor, textTransform: 'uppercase' }}>
            {strategy === 'iron_condor' ? 'IC' : strategy === 'straddle' ? 'STRD' : 'STRG'}
          </div>
        )}
        <div style={{ flex: 1 }}>
          <div style={{ fontSize: 28, fontWeight: 900, color: '#e2e8f0', fontFamily: MONO, lineHeight: 1 }}>
            {resolvedStrike ?? '—'}
          </div>
          {resolvedDelta != null && resolvedDelta !== 0 ? (
            <div style={{ fontSize: 9, color: '#64748b', marginTop: 1 }}>
              Δ <span style={{ color: '#60a5fa', fontWeight: 700 }}>{targetDelta}</span> → <span style={{ color: '#94a3b8' }}>{Math.abs(resolvedDelta).toFixed(3)}</span>
            </div>
          ) : resolvedStrike ? (
            <div style={{ fontSize: 9, color: '#64748b', marginTop: 1 }}>
              Δ target <span style={{ color: '#60a5fa', fontWeight: 700 }}>{targetDelta}</span>
            </div>
          ) : snapshot ? (
            <div style={{ fontSize: 9, color: '#f59e0b' }}>Resolving...</div>
          ) : null}
        </div>
      </div>

      {/* ═══ DELTA PRESETS ══════════════════════════════════════════════════ */}
      <div style={{ display: 'flex', gap: 2 }}>
        {DELTA_PRESETS.map(d => (
          <button key={d} onClick={() => setTargetDelta(d)} style={{
            flex: 1, padding: '7px 0', borderRadius: 5,
            border: targetDelta === d ? '1.5px solid rgba(96,165,250,0.7)' : '1px solid rgba(100,116,139,0.18)',
            background: targetDelta === d ? 'rgba(96,165,250,0.12)' : 'rgba(15,23,42,0.6)',
            color: targetDelta === d ? '#60a5fa' : '#64748b',
            fontWeight: targetDelta === d ? 900 : 600, fontSize: 12, fontFamily: MONO, cursor: 'pointer',
          }}>{d.toFixed(2)}</button>
        ))}
      </div>

      {/* ═══ THREE PRICE CARDS: CHAIN → CREDIT/DEBIT → TARGET ═════════════ */}
      <div style={{ display: 'flex', gap: 3 }}>
        {/* CHAIN / MID card */}
        <div style={{
          flex: 1, borderRadius: 6, padding: '8px 4px', textAlign: 'center',
          border: '1.5px solid rgba(74,222,128,0.25)', background: 'rgba(15,23,42,0.7)',
        }}>
          <div style={{ fontSize: 8, fontWeight: 700, color: '#6ee7b7', textTransform: 'uppercase', letterSpacing: '0.5px' }}>
            {isDebit ? 'MID' : 'CHAIN'}
          </div>
          <div style={{
            fontSize: 22, fontWeight: 900, fontFamily: MONO, lineHeight: 1.3,
            color: creditFlash || (chainCredit != null ? '#4ade80' : '#334155'),
          }}>
            {chainCredit != null ? chainCredit.toFixed(2) : '—'}
          </div>
          <div style={{ fontSize: 7, color: '#475569' }}>
            {isDebit ? 'total mid' : 'net mid'}
          </div>
        </div>

        {/* Arrow */}
        <div style={{ display: 'flex', alignItems: 'center', color: '#334155', fontSize: 12 }}>→</div>

        {/* CREDIT/DEBIT (editable) */}
        <div style={{
          flex: 1.2, borderRadius: 6, padding: '8px 4px', textAlign: 'center',
          border: `2px solid ${isDebit ? 'rgba(96,165,250,0.5)' : 'rgba(251,191,36,0.5)'}`,
          background: isDebit ? 'rgba(96,165,250,0.05)' : 'rgba(251,191,36,0.05)',
        }}>
          <div style={{ fontSize: 8, fontWeight: 700, color: isDebit ? '#93c5fd' : '#fcd34d', textTransform: 'uppercase', letterSpacing: '0.5px' }}>
            {isDebit ? 'DEBIT' : 'CREDIT'}
          </div>
          <input type="number" step="0.05"
            value={overrideCredit !== null ? overrideCredit : (chainCredit != null ? chainCredit : '')}
            onChange={e => { const v = parseFloat(e.target.value); setOverrideCredit(isNaN(v) ? null : Math.max(0.01, v)) }}
            onFocus={e => e.target.select()}
            style={{
              width: '90%', background: 'transparent', border: 'none', outline: 'none',
              fontSize: 22, fontWeight: 900, color: isDebit ? '#60a5fa' : '#fbbf24',
              fontFamily: MONO, textAlign: 'center', lineHeight: 1.3,
            }}
          />
          <div style={{ fontSize: 7, color: '#475569' }}>editable</div>
        </div>

        {/* Arrow */}
        <div style={{ display: 'flex', alignItems: 'center', color: '#334155', fontSize: 12 }}>→</div>

        {/* TARGET card */}
        <div style={{
          flex: 1, borderRadius: 6, padding: '8px 4px', textAlign: 'center',
          border: '1.5px solid rgba(74,222,128,0.25)', background: 'rgba(15,23,42,0.7)',
        }}>
          <div style={{ fontSize: 8, fontWeight: 700, color: '#4ade80', textTransform: 'uppercase', letterSpacing: '0.5px' }}>
            TARGET +{profitPct}%
          </div>
          <div style={{ fontSize: 22, fontWeight: 900, color: '#4ade80', fontFamily: MONO, lineHeight: 1.3 }}>
            {credit > 0 ? targetClosePrice.toFixed(2) : '—'}
          </div>
          <div style={{ fontSize: 7, color: '#475569' }}>
            {profitDollars > 0 ? `+$${profitDollars.toLocaleString()}` : ''}
          </div>
        </div>
      </div>

      {/* ═══ WIDTH PRESETS (credit spread / IC only) ═══════════════════════ */}
      {showWidth && (
        <div style={{
          display: 'flex', alignItems: 'center', gap: 3, padding: '3px 6px',
          borderRadius: 5, border: '1px solid rgba(251,191,36,0.15)', background: 'rgba(15,23,42,0.5)',
        }}>
          <span style={{ fontSize: 9, fontWeight: 800, color: '#fbbf24', marginRight: 2 }}>WIDTH</span>
          {WIDTH_PRESETS.map(w => (
            <button key={w} onClick={() => setWidth(w)} style={{
              flex: 1, padding: '6px 0', borderRadius: 4,
              border: width === w ? '1.5px solid rgba(251,191,36,0.6)' : '1px solid rgba(100,116,139,0.15)',
              background: width === w ? 'rgba(251,191,36,0.12)' : 'rgba(15,23,42,0.6)',
              color: width === w ? '#fbbf24' : '#64748b',
              fontWeight: width === w ? 900 : 600, fontSize: 13, fontFamily: MONO, cursor: 'pointer',
            }}>{w}</button>
          ))}
        </div>
      )}

      {/* ═══ CAPITAL + QTY ════════════════════════════════════════════════ */}
      <div style={{ display: 'flex', gap: 3 }}>
        {/* Capital */}
        <div style={{
          flex: 1, borderRadius: 6, padding: '8px 10px',
          border: '1px solid rgba(100,116,139,0.2)', background: 'rgba(15,23,42,0.6)',
        }}>
          <div style={{ fontSize: 8, fontWeight: 700, color: '#64748b', textTransform: 'uppercase', marginBottom: 2 }}>CAPITAL</div>
          <div style={{ display: 'flex', alignItems: 'baseline', gap: 3 }}>
            <span style={{ fontSize: 10, color: '#64748b' }}>$</span>
            <input type="number" value={capital} onChange={e => setCapital(e.target.value)} onFocus={e => e.target.select()} style={{
              flex: 1, background: 'transparent', border: 'none', outline: 'none',
              color: '#e2e8f0', fontFamily: MONO, fontSize: 20, fontWeight: 900, width: '100%',
            }} />
          </div>
          {/* Cost progress bar */}
          {credit > 0 && (
            <div style={{ marginTop: 4 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 2 }}>
                <span style={{ fontSize: 8, color: '#64748b' }}>cost</span>
                <span style={{
                  fontSize: 9, fontWeight: 800, fontFamily: MONO,
                  color: costPct > 90 ? '#f87171' : costPct > 70 ? '#fbbf24' : '#94a3b8',
                }}>
                  ${maxLoss.toLocaleString('en-US', { maximumFractionDigits: 0 })} {costPct}%
                </span>
              </div>
              <div style={{ height: 3, borderRadius: 2, background: 'rgba(255,255,255,0.06)', overflow: 'hidden' }}>
                <div style={{
                  height: '100%', borderRadius: 2, width: `${Math.min(costPct, 100)}%`,
                  background: costPct > 90 ? '#ef4444' : costPct > 70 ? '#f59e0b' : '#fbbf24',
                  transition: 'width 0.3s ease',
                }} />
              </div>
            </div>
          )}
        </div>

        {/* QTY */}
        <div style={{
          minWidth: 80, borderRadius: 6, padding: '8px 8px', textAlign: 'center',
          border: '1px solid rgba(96,165,250,0.3)', background: 'rgba(15,23,42,0.6)',
        }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 2 }}>
            <span style={{ fontSize: 8, fontWeight: 700, color: '#60a5fa' }}>QTY</span>
            <button onClick={() => setQtyMode(qtyMode === 'auto' ? 'manual' : 'auto')} style={{
              fontSize: 7, padding: '1px 5px', borderRadius: 3, border: '1px solid rgba(96,165,250,0.4)',
              background: qtyMode === 'auto' ? 'rgba(96,165,250,0.18)' : 'transparent',
              color: '#60a5fa', fontWeight: 800, fontFamily: MONO, cursor: 'pointer',
            }}>{qtyMode === 'auto' ? 'AUTO' : 'MAN'}</button>
          </div>
          {qtyMode === 'auto' ? (
            <div style={{ fontSize: 28, fontWeight: 900, color: '#60a5fa', fontFamily: MONO, lineHeight: 1 }}>{qty}</div>
          ) : (
            <input type="number" min={1} value={manualQty} onChange={e => setManualQty(Math.max(1, parseInt(e.target.value) || 1))}
              onFocus={e => e.target.select()} style={{
              width: '100%', background: 'transparent', border: 'none', outline: 'none',
              fontSize: 28, fontWeight: 900, color: '#60a5fa', fontFamily: MONO, textAlign: 'center', lineHeight: 1,
            }} />
          )}
          <div style={{ fontSize: 8, color: '#475569', marginTop: 2 }}>×{multiplier}</div>
        </div>
      </div>

      {/* ═══ PROFIT TARGET ═══════════════════════════════════════════════════ */}
      <div style={{
        borderRadius: 6, padding: '8px 10px',
        border: '1px solid rgba(74,222,128,0.2)', background: 'rgba(15,23,42,0.5)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', marginBottom: 4 }}>
          <span style={{ fontSize: 8, fontWeight: 700, color: '#64748b', textTransform: 'uppercase' }}>PROFIT TARGET</span>
          {credit > 0 && (
            <span style={{ marginLeft: 'auto', fontSize: 9, fontWeight: 800, color: '#4ade80', fontFamily: MONO }}>
              +{profitPct}% → ${targetClosePrice.toFixed(2)} +${profitDollars.toLocaleString()}
            </span>
          )}
        </div>
        {/* Preset buttons */}
        <div style={{ display: 'flex', gap: 2, marginBottom: 4 }}>
          {PROFIT_PRESETS.map(p => (
            <button key={p} onClick={() => setProfitPct(p)} style={{
              flex: 1, padding: '5px 0', borderRadius: 4,
              border: profitPct === p ? '1.5px solid rgba(74,222,128,0.6)' : '1px solid rgba(100,116,139,0.15)',
              background: profitPct === p ? 'rgba(74,222,128,0.14)' : 'rgba(15,23,42,0.6)',
              color: profitPct === p ? '#4ade80' : '#64748b',
              fontWeight: profitPct === p ? 900 : 600, fontSize: 11, fontFamily: MONO, cursor: 'pointer',
            }}>{p}%</button>
          ))}
        </div>
        {/* Editable % and $ */}
        <div style={{ display: 'flex', gap: 3 }}>
          <div style={{
            flex: 1, display: 'flex', alignItems: 'center', gap: 3, padding: '4px 8px', borderRadius: 5,
            border: '1px solid rgba(74,222,128,0.25)', background: 'rgba(15,23,42,0.6)',
          }}>
            <span style={{ fontSize: 10, color: '#4ade80', fontWeight: 700 }}>%</span>
            <input type="number" value={customProfitPct}
              onChange={e => { setCustomProfitPct(e.target.value); const v = parseFloat(e.target.value); if (!isNaN(v) && v >= 1 && v <= 500) setProfitPct(v) }}
              onFocus={e => e.target.select()}
              style={{ flex: 1, background: 'transparent', border: 'none', outline: 'none', color: '#4ade80', fontFamily: MONO, fontSize: 15, fontWeight: 900, textAlign: 'center' }}
            />
          </div>
          <div style={{
            flex: 1, display: 'flex', alignItems: 'center', gap: 3, padding: '4px 8px', borderRadius: 5,
            border: '1px solid rgba(74,222,128,0.15)', background: 'rgba(15,23,42,0.6)',
          }}>
            <span style={{ fontSize: 10, color: '#4ade80', fontWeight: 700 }}>$</span>
            <span style={{ flex: 1, color: '#4ade80', fontFamily: MONO, fontSize: 15, fontWeight: 900, textAlign: 'center' }}>
              {profitDollars > 0 ? profitDollars.toLocaleString() : '—'}
            </span>
          </div>
        </div>
      </div>

      {/* ═══ BROKER WARNING ═══════════════════════════════════════════════════ */}
      {brokerBlocked && (
        <div style={{ padding: '6px 10px', borderRadius: 6, textAlign: 'center', background: 'rgba(248,113,113,0.08)', border: '1px solid rgba(248,113,113,0.25)', color: '#f87171', fontSize: 10, fontWeight: 700, fontFamily: MONO }}>
          ⚠ {selectedBroker.toUpperCase()} cannot trade {symbol} (futures). Switch to IBKR.
        </div>
      )}

      {/* ═══ ORDER TYPE TOGGLE ═══════════════════════════════════════════════ */}
      <div style={{ display: 'flex', gap: 0, borderRadius: 5, overflow: 'hidden', border: '1px solid rgba(100,116,139,0.25)', flexShrink: 0 }}>
        {(['limit', 'market'] as const).map(t => (
          <button key={t} onClick={() => setOrderType(t)} style={{
            flex: 1, padding: '5px 0', border: 'none',
            background: orderType === t ? (t === 'market' ? 'rgba(245,158,11,0.15)' : 'rgba(96,165,250,0.12)') : 'rgba(15,23,42,0.7)',
            color: orderType === t ? (t === 'market' ? '#f59e0b' : '#60a5fa') : '#475569',
            fontWeight: orderType === t ? 900 : 600, fontSize: 9, fontFamily: MONO, cursor: 'pointer',
            borderBottom: orderType === t ? `2px solid ${t === 'market' ? '#f59e0b' : '#60a5fa'}` : '2px solid transparent',
          }}>{t === 'limit' ? 'LMT' : 'MKT'}</button>
        ))}
      </div>

      {/* ═══ BIG SUBMIT BUTTON ═══════════════════════════════════════════════ */}
      <button onClick={handleSubmit} disabled={!canTrade} style={{
        width: '100%', padding: '10px 0', borderRadius: 6, flexShrink: 0, marginTop: 'auto',
        border: !canTrade ? '1.5px solid rgba(100,116,139,0.15)' :
          isDebit ? '2px solid rgba(96,165,250,0.7)' :
          direction === 'P' ? '2px solid rgba(239,68,68,0.7)' : '2px solid rgba(74,222,128,0.7)',
        background: !canTrade ? 'rgba(30,41,59,0.5)' :
          isDebit ? 'linear-gradient(135deg, rgba(96,165,250,0.20) 0%, rgba(34,211,238,0.12) 100%)' :
          direction === 'P' ? 'linear-gradient(135deg, rgba(239,68,68,0.20) 0%, rgba(249,115,22,0.12) 100%)' :
          'linear-gradient(135deg, rgba(74,222,128,0.20) 0%, rgba(34,197,94,0.12) 100%)',
        color: !canTrade ? '#475569' : isDebit ? '#60a5fa' : direction === 'P' ? '#f87171' : '#4ade80',
        fontWeight: 900, fontSize: 12, fontFamily: MONO,
        cursor: !canTrade ? 'not-allowed' : 'pointer',
        opacity: submitting ? 0.5 : 1,
      }}>
        {submitting ? '⏳ ...' :
          !resolved ? 'Waiting for chain...' :
          credit <= 0 && orderType === 'limit' ? 'Waiting for pricing...' :
          brokerBlocked ? `${selectedBroker.toUpperCase()} ✗ ${symbol}` :
          orderType === 'market' ? `MKT ${isDebit ? 'BUY' : 'SELL'} ${dirLabel} ${qty}` :
          `${isDebit ? 'BUY' : 'SELL'} ${dirLabel} ${qty} @ $${credit.toFixed(2)}`
        }
      </button>
      {/* Sub info */}
      {canTrade && (
        <div style={{ textAlign: 'center', fontSize: 7, color: '#475569', marginTop: -1, fontFamily: MONO }}>
          → ${targetClosePrice.toFixed(2)} (+{profitPct}%) · loss ${maxLoss.toLocaleString('en-US', { maximumFractionDigits: 0 })} · {selectedBroker.toUpperCase()}
        </div>
      )}

      {/* ═══ TOAST — fixed overlay, never clipped ════════════════════════════ */}
      {toast && (
        <div style={{
          position: 'fixed', bottom: 70, right: 20, zIndex: 9999,
          padding: '10px 18px', borderRadius: 8, maxWidth: 380,
          background: toast.tone === 'ok'
            ? 'linear-gradient(135deg, rgba(74,222,128,0.20), rgba(34,197,94,0.30))'
            : 'linear-gradient(135deg, rgba(248,113,113,0.20), rgba(220,38,38,0.30))',
          border: `1.5px solid ${toast.tone === 'ok' ? 'rgba(74,222,128,0.5)' : 'rgba(248,113,113,0.5)'}`,
          color: toast.tone === 'ok' ? '#4ade80' : '#f87171',
          fontSize: 11, fontWeight: 700, fontFamily: MONO,
          boxShadow: '0 4px 24px rgba(0,0,0,0.5)',
          backdropFilter: 'blur(8px)',
        }}>{toast.msg}</div>
      )}
    </div>
  )
}
