/**
 * ScalpPanel — Elite Scalper v3.
 *
 * Redesigned for fast scalping:
 *  • Large, finger-friendly cards — nothing hidden
 *  • Quantity always visible and prominent
 *  • Strike selection: delta presets + inline manual input side-by-side
 *  • BID / LIMIT / TARGET as tall cards with real-time flash
 *  • Capital + Qty in a dedicated row with large numbers
 *  • Profit presets + dual % / $ inputs in a clear section
 *  • BUY button full-width, tall, unmissable
 */

import { useState, useEffect, useRef, useMemo } from 'react'
import type { DeltaLadderSnapshot, DeltaLadderRow, ManualOrderState } from '../../types/manual-orders'
import { getMultiplier, calcMaxContracts, calcCost } from '../../utils/instruments'
import { sendPreTradeAlert } from '../../services/manualOrdersApi'
import { toast } from '../core/Toast'
import { useConfigDomain } from '../../hooks/useConfig'

interface ScalpPanelProps {
  snapshot: DeltaLadderSnapshot | null
  state: ManualOrderState
  onStateChange: (partial: Partial<ManualOrderState>) => void
  onBuy: (params: {
    strike: number
    right: 'C' | 'P'
    limitPrice: number
    quantity: number
    sellPercentage: number
    orderType: 'limit' | 'market'
  }) => void | Promise<unknown>  // return the order request's promise: the BUY button stays "sending" until it settles
  disabled: boolean
  onCapitalChange?: (capital: number) => void
  chainSelection?: {
    strike: number
    right: 'C' | 'P'
    price: number
    priceType: 'bid' | 'ask' | 'mid'
  } | null
  selectedBroker?: string
}

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"
const PROFIT_PRESETS = [5, 10, 15, 25, 40, 50]
const DELTA_PRESETS = [0.10, 0.20, 0.30, 0.40, 0.50]
const DISCOUNT_PCT_PRESETS = [0, 5, 10, 15]

function getEsOptionTick(price: number, broker?: string): number {
  // Tastytrade: ES/NQ futures options always use $0.25 ticks
  if (broker === 'tastytrade') return 0.25
  if (price < 5.00)   return 0.05
  if (price < 20.00)  return 0.10
  if (price < 100.00) return 0.25
  return 0.50
}
function getSpxOptionTick(price: number): number { return price < 3.00 ? 0.05 : 0.10 }
function getOptionTick(price: number, symbol: string, broker?: string): number {
  const s = symbol.toUpperCase()
  if (s === 'ES' || s === 'MES') return getEsOptionTick(price, broker)
  if (s === 'NQ' || s === 'MNQ') {
    // Tastytrade: $0.25 for all NQ futures option prices
    if (broker === 'tastytrade') return 0.25
    return price < 100 ? 0.05 : 0.25
  }
  if (s === 'SPX' || s === 'SPXW') return getSpxOptionTick(price)
  return 0.01
}
function snapToTick(price: number, symbol: string, broker?: string): number {
  const tick = getOptionTick(price, symbol, broker)
  const scale = 10000
  const priceInt = Math.round(price * scale)
  const tickInt  = Math.round(tick  * scale)
  const snapped  = Math.floor(priceInt / tickInt) * tickInt / scale
  return Math.round(snapped * 100) / 100
}

// snapToTickUp: for target prices, round UP to the nearest tick so we never
// accidentally set a target below what the % implies. E.g. 25% on $4.10 =
// $5.125 → up to $5.15 (not down to $5.10 which undershoots the target).
function snapToTickUp(price: number, symbol: string, broker?: string): number {
  const tick = getOptionTick(price, symbol, broker)
  const scale = 10000
  const priceInt = Math.round(price * scale)
  const tickInt  = Math.round(tick  * scale)
  // Ceiling: round up to next tick unless already exactly on a tick boundary
  const snapped = Math.ceil(priceInt / tickInt) * tickInt / scale
  return Math.round(snapped * 100) / 100
}
function applyDiscount(basePrice: number, discountPct: number, symbol: string, broker?: string): number {
  if (discountPct <= 0) return snapToTick(basePrice, symbol, broker)
  const discounted = basePrice * (1 - discountPct / 100)
  return Math.max(0.05, snapToTick(discounted, symbol, broker))
}

export function profitDollarsToPct(profitDollars: number, cost: number): number {
  if (!cost || cost <= 0) return 0
  if (profitDollars <= 0) return 0
  return Math.round((profitDollars / cost) * 1000) / 10
}
export function pctToProfitDollars(pct: number, cost: number): number {
  if (!cost || cost <= 0) return 0
  if (pct <= 0) return 0
  return Math.round(cost * (pct / 100))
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

/**
 * Tracks the wall-clock time of the last meaningful change to `value`.
 * Re-renders periodically so consumers can display "Xs ago" without
 * latching to stale references.  Used to surface dead-feed conditions.
 */
function useTickAge(value: number | null | undefined): { ageMs: number; lastChange: number } {
  const lastChangeRef = useRef<number>(Date.now())
  const prevValueRef = useRef<number | null | undefined>(value)
  const [, forceTick] = useState(0)

  useEffect(() => {
    if (value !== prevValueRef.current && value != null) {
      lastChangeRef.current = Date.now()
      prevValueRef.current = value
    }
  }, [value])

  // Re-render every 500ms so the badge turns colour when feed goes silent.
  useEffect(() => {
    const id = setInterval(() => forceTick((n) => (n + 1) % 1_000_000), 500)
    return () => clearInterval(id)
  }, [])

  return { ageMs: Date.now() - lastChangeRef.current, lastChange: lastChangeRef.current }
}

function findClosestDeltaRow(rows: DeltaLadderRow[], target: number): DeltaLadderRow | null {
  if (!rows.length) return null
  let best: DeltaLadderRow | null = null
  let bestDist = Infinity
  for (const row of rows) {
    if (row.delta == null) continue
    const dist = Math.abs(Math.abs(row.delta) - target)
    if (dist < bestDist) { bestDist = dist; best = row }
  }
  return best
}

/* ═══════════════════════════════════════════════════════════════════
   ModifyLimitDialog — isolated component so its own state is never
   clobbered by ScalpPanel re-renders (live bid ticks, etc.)
   ═══════════════════════════════════════════════════════════════════ */
interface ModifyLimitDialogProps {
  initialPrice: string
  initialQty: string
  strike: number | null
  rightLabel: string
  symbol: string
  capital: string
  /** Active profit % so we can preview the target sell price live */
  profitPct: number
  /** Live bid for "snap to bid" reference and discount preview */
  liveBid: number | null
  /** Selected broker — used for broker-specific qty calculation */
  broker?: string
  onApply: (price: number, qty: number) => void
  onApplyAndBuy: (price: number, qty: number) => void
  onClose: () => void
}

function ModifyLimitDialog({ initialPrice, initialQty, strike, rightLabel, symbol, capital, profitPct, liveBid, broker, onApply, onApplyAndBuy, onClose }: ModifyLimitDialogProps) {
  const [price, setPrice] = useState(initialPrice)
  const [qty, setQty] = useState(initialQty)
  const [qtyError, setQtyError] = useState<string | null>(null)

  // Snap a raw price string to tick and return the final price number (or null if invalid)
  const snapPrice = (raw: string): number | null => {
    const p = parseFloat(raw)
    if (!p || p <= 0) return null
    const tick = getOptionTick(p, symbol)
    const scale = 10000
    const snapped = Math.floor(Math.round(p * scale) / Math.round(tick * scale)) * Math.round(tick * scale) / scale
    return Math.round(Math.max(0.05, snapped) * 100) / 100
  }

  // When price changes, auto-recalculate qty based on capital
  const handlePriceChange = (v: string) => {
    if (v !== '' && !/^\d*\.?\d*$/.test(v)) return
    setPrice(v)
    const capNum = parseFloat(capital) || 0
    if (capNum > 0) {
      const finalPrice = snapPrice(v)
      if (finalPrice) {
        const maxQty = calcMaxContracts(capNum, finalPrice, symbol, broker)
        setQty(String(maxQty))
        setQtyError(null)
      }
    }
  }

  const handleApply = () => {
    const newQty = parseInt(qty)
    if (!newQty || newQty <= 0) return

    const finalPrice = snapPrice(price)
    if (!finalPrice) return

    const capNum = parseFloat(capital) || 0

    // If qty exceeds capital, cap it and apply immediately (don't make user click twice)
    if (capNum > 0) {
      const modifiedCost = calcCost(newQty, finalPrice, symbol)
      if (modifiedCost > capNum) {
        const maxQty = calcMaxContracts(capNum, finalPrice, symbol, broker)
        setQtyError(`Exceeds capital — capped at ${maxQty}`)
        onApplyAndBuy(finalPrice, maxQty)
        return
      }
    }

    setQtyError(null)
    onApplyAndBuy(finalPrice, newQty)
  }

  return (
    <div
      style={{ position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.75)', display: 'flex', alignItems: 'center', justifyContent: 'center', zIndex: 10000 }}
      onMouseDown={(e) => { if (e.target === e.currentTarget) onClose() }}
    >
      <form
        onSubmit={(e) => { e.preventDefault(); handleApply() }}
        style={{ background: 'linear-gradient(180deg, #0d1a2e 0%, #0a1018 100%)', border: '1px solid rgba(201,168,76,0.35)', borderRadius: 12, padding: '18px', minWidth: 320, maxWidth: 380, fontFamily: MONO }}
        onMouseDown={(e) => e.stopPropagation()}
        onKeyDown={(e) => { if (e.key === 'Escape') { e.preventDefault(); onClose() } }}
      >
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 14, paddingBottom: 10, borderBottom: '1px solid rgba(201,168,76,0.2)' }}>
          <span style={{ fontWeight: 900, color: '#c9a84c', letterSpacing: '1px', textTransform: 'uppercase', fontSize: 12 }}>Modify Limit</span>
          <button type="button" onClick={onClose} style={{ background: 'none', border: 'none', color: '#94a3b8', cursor: 'pointer', fontSize: 18 }}>✕</button>
        </div>
        <div style={{ marginBottom: 12, fontSize: 11, color: '#94a3b8', display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          <span>{strike} {rightLabel} · {symbol}</span>
          {liveBid != null && liveBid > 0 && (
            <button type="button"
              onClick={() => handlePriceChange(liveBid.toFixed(2))}
              title="Snap entry to current live bid"
              style={{
                fontSize: 9, padding: '2px 8px', borderRadius: 4,
                border: '1px solid rgba(74,222,128,0.4)',
                background: 'rgba(74,222,128,0.08)',
                color: '#86efac', fontWeight: 800, fontFamily: MONO, cursor: 'pointer',
              }}>↻ snap to BID ${liveBid.toFixed(2)}</button>
          )}
        </div>
        <div style={{ marginBottom: 10 }}>
          <div style={{ fontSize: 9, color: '#475569', fontWeight: 700, textTransform: 'uppercase', marginBottom: 5 }}>New Limit Price</div>
          <input
            autoFocus
            type="text"
            inputMode="decimal"
            value={price}
            onChange={(e) => handlePriceChange(e.target.value)}
            onFocus={(e) => e.currentTarget.select()}
            style={{ width: '100%', padding: '9px 10px', borderRadius: 7, border: '1px solid rgba(201,168,76,0.35)', background: '#0b1120', color: '#c9a84c', fontFamily: MONO, fontSize: 14, fontWeight: 800, boxSizing: 'border-box', outline: 'none' }}
          />
        </div>
        <div style={{ marginBottom: 14 }}>
          <div style={{ fontSize: 9, color: '#475569', fontWeight: 700, textTransform: 'uppercase', marginBottom: 5 }}>Quantity</div>
          <input
            type="text"
            inputMode="numeric"
            value={qty}
            onChange={(e) => {
              const v = e.target.value
              if (v === '' || /^\d+$/.test(v)) { setQty(v); setQtyError(null) }
            }}
            onFocus={(e) => e.currentTarget.select()}
            style={{ width: '100%', padding: '9px 10px', borderRadius: 7, border: `1px solid ${qtyError ? 'rgba(248,113,113,0.5)' : 'rgba(125,211,252,0.3)'}`, background: '#0b1120', color: '#7dd3fc', fontFamily: MONO, fontSize: 14, fontWeight: 800, boxSizing: 'border-box', outline: 'none' }}
          />
          {qtyError && <div style={{ fontSize: 9, color: '#f87171', marginTop: 4 }}>{qtyError}</div>}
        </div>

        {/* Live target preview — re-anchors to whatever the user types here.
            Eliminates the "did the modify keep my target %?" question. */}
        {(() => {
          const p = parseFloat(price)
          const q = parseInt(qty)
          if (!p || p <= 0 || !q || q <= 0 || profitPct <= 0) return null
          const tgt = parseFloat((p * (1 + profitPct / 100)).toFixed(2))
          const profitDollars = Math.round((tgt - p) * q * getMultiplier(symbol))
          return (
            <div style={{
              marginBottom: 14, padding: '8px 10px', borderRadius: 7,
              background: 'rgba(74,222,128,0.06)', border: '1px solid rgba(74,222,128,0.25)',
              display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 4, alignItems: 'center',
            }}>
              <div>
                <div style={{ fontSize: 7, color: '#6ee7b7', fontWeight: 800, letterSpacing: '0.5px', textTransform: 'uppercase' }}>
                  Target +{profitPct}%
                </div>
                <div style={{ fontSize: 16, fontWeight: 900, color: '#4ade80', fontFamily: MONO, lineHeight: 1.1 }}>
                  ${tgt.toFixed(2)}
                </div>
              </div>
              <div style={{ textAlign: 'right' }}>
                <div style={{ fontSize: 7, color: '#6ee7b7', fontWeight: 800, letterSpacing: '0.5px', textTransform: 'uppercase' }}>
                  If hit
                </div>
                <div style={{ fontSize: 14, fontWeight: 900, color: '#86efac', fontFamily: MONO, lineHeight: 1.1 }}>
                  +${profitDollars.toLocaleString()}
                </div>
              </div>
            </div>
          )
        })()}
        <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
          <button type="button" onClick={onClose}
            style={{ padding: '8px 16px', borderRadius: 7, border: '1px solid #1e293b', background: 'transparent', color: '#94a3b8', fontWeight: 700, fontSize: 11, fontFamily: MONO, cursor: 'pointer' }}>
            Cancel
          </button>
          <button type="submit"
            style={{ padding: '8px 16px', borderRadius: 7, border: '1px solid rgba(201,168,76,0.55)', background: 'rgba(201,168,76,0.16)', color: '#c9a84c', fontWeight: 800, fontSize: 11, fontFamily: MONO, cursor: 'pointer' }}>
            Apply
          </button>
        </div>
      </form>
    </div>
  )
}

/* ═══════════════════════════════════════════════════════════════════
   ScalpPanel — main component
   ═══════════════════════════════════════════════════════════════════ */
export function ScalpPanel({ snapshot, state, onStateChange, onBuy, disabled, onCapitalChange, chainSelection, selectedBroker }: ScalpPanelProps) {
  const [right, setRight] = useState<'C' | 'P'>('C')
  const [targetDelta, setTargetDelta] = useState<string>('0.30')
  const [capital, setCapital] = useState<string>('5000')
  // Notify parent of capital value on mount and changes
  useEffect(() => {
    const num = parseFloat(capital) || 0
    onCapitalChange?.(num)
  }, [capital, onCapitalChange])
  const [discountPct, setDiscountPct] = useState<string>('5')
  const [customDiscountInput, setCustomDiscountInput] = useState<string>('')
  const [qtyMode, setQtyMode] = useState<'auto' | 'manual'>('auto')
  const [manualQty, setManualQty] = useState<number>(1)
  const [customProfit, setCustomProfit] = useState<string>('')
  const [profitDollarInput, setProfitDollarInput] = useState<string>('')
  const [manualStrike, setManualStrike] = useState<string>('')
  const [strikeMode, setStrikeMode] = useState<'delta' | 'manual' | 'chain'>('delta')
  const [chainPriceType, setChainPriceType] = useState<'bid' | 'ask' | 'mid' | null>(null)
  const [showModifyDialog, setShowModifyDialog] = useState(false)
  const [modifyInitialPrice, setModifyInitialPrice] = useState<string>('')

  // ── Global order config: entry_price_mode (bid/mid/ask) ──────────────
  // Reads from config_order table via API. Manual trades respect this global setting.
  const { data: orderConfig } = useConfigDomain('order')
  const entryPriceMode: 'bid' | 'mid' | 'ask' = (orderConfig?.data?.values?.entry_price_mode as 'bid' | 'mid' | 'ask') || 'mid'
  const [modifyInitialQty, setModifyInitialQty] = useState<string>('')
  const [overrideLimitPrice, setOverrideLimitPrice] = useState<number | null>(null)
  const [overrideIsManual, setOverrideIsManual] = useState<boolean>(false)
  const [overrideQty, setOverrideQty] = useState<number | null>(null)
  const liveLimitRef = useRef<number | null>(null)
  const liveStrikeRef = useRef<number | null>(null)
  const liveRightRef = useRef<'C' | 'P'>('C')

  const prevChainSelection = useRef<typeof chainSelection>(null)
  useEffect(() => {
    if (!chainSelection) return
    const prev = prevChainSelection.current
    if (prev && prev.strike === chainSelection.strike && prev.right === chainSelection.right && prev.price === chainSelection.price) return
    prevChainSelection.current = chainSelection
    setRight(chainSelection.right)
    setManualStrike(String(chainSelection.strike))
    setStrikeMode('chain')
    setChainPriceType(chainSelection.priceType)
    setOverrideLimitPrice(chainSelection.price)
    setOverrideIsManual(false)
    setOverrideQty(null)
    setQtyMode('auto')
  }, [chainSelection, state.symbol])

  const targetDeltaNum = parseFloat(targetDelta) || 0
  const deltaResolvedRow = useMemo<DeltaLadderRow | null>(() => {
    if (!snapshot) return null
    const rows = right === 'C' ? snapshot.calls : snapshot.puts
    return findClosestDeltaRow(rows, targetDeltaNum)
  }, [snapshot, right, targetDeltaNum])

  const manualResolvedRow = useMemo<DeltaLadderRow | null>(() => {
    if (strikeMode === 'delta') return null
    const strikeNum = parseFloat(manualStrike)
    if (!strikeNum || !snapshot) return null
    const rows = right === 'C' ? snapshot.calls : snapshot.puts
    const exact = rows.find(r => r.strike === strikeNum)
    if (exact) return exact
    let best: DeltaLadderRow | null = null
    let bestDist = Infinity
    for (const row of rows) {
      const dist = Math.abs(row.strike - strikeNum)
      if (dist < bestDist) { bestDist = dist; best = row }
    }
    return best
  }, [snapshot, right, manualStrike, strikeMode])

  const resolvedRow = strikeMode === 'delta' ? deltaResolvedRow : manualResolvedRow
  const liveBid    = resolvedRow?.bid ?? null
  const liveAsk    = resolvedRow?.ask ?? null
  const liveDelta  = resolvedRow?.delta ?? null
  const resolvedStrike = resolvedRow?.strike ?? null
  const isStale    = resolvedRow?.stale ?? false

  const prevSymbolRef = useRef(state.symbol)
  useEffect(() => {
    if (state.symbol !== prevSymbolRef.current) {
      prevSymbolRef.current = state.symbol
      setOverrideLimitPrice(null); setOverrideIsManual(false); setOverrideQty(null)
      setQtyMode('auto'); setStrikeMode('delta'); setManualStrike(''); setChainPriceType(null)
      setProfitDollarInput('')
    }
  }, [state.symbol])

  const prevResolvedStrikeRef = useRef<number | null | undefined>(undefined)
  useEffect(() => {
    if (strikeMode !== 'chain') {
      if (prevResolvedStrikeRef.current !== undefined && prevResolvedStrikeRef.current !== resolvedStrike) {
        setOverrideLimitPrice(null); setOverrideIsManual(false)
      }
      prevResolvedStrikeRef.current = resolvedStrike
    }
  }, [resolvedStrike, strikeMode])

  const discountPctNum = Math.max(0, parseFloat(discountPct) || 0)
  const capitalNum     = parseFloat(capital) || 0
  const multiplier     = getMultiplier(state.symbol)

  const calculatedLimitPrice = (() => {
    if (liveBid == null) return null
    // Use the global entry_price_mode from config_order
    let basePrice: number
    if (entryPriceMode === 'ask' && liveAsk != null) {
      basePrice = liveAsk
    } else if (entryPriceMode === 'mid' && liveBid != null && liveAsk != null) {
      basePrice = (liveBid + liveAsk) / 2
    } else {
      basePrice = liveBid  // fallback to bid
    }
    return applyDiscount(basePrice, discountPctNum, state.symbol, selectedBroker)
  })()
  const limitPrice = (() => {
    if (overrideLimitPrice === null) return calculatedLimitPrice
    if (!overrideIsManual) {
      // For chain-selected strikes, apply discount from the entry_price_mode base,
      // not hardcoded bid. Respects global config_order.entry_price_mode.
      let discountBase: number
      if (entryPriceMode === 'ask' && liveAsk != null) {
        discountBase = liveAsk
      } else if (entryPriceMode === 'mid' && liveBid != null && liveAsk != null) {
        discountBase = (liveBid + liveAsk) / 2
      } else {
        discountBase = liveBid ?? overrideLimitPrice
      }
      return applyDiscount(discountBase, discountPctNum, state.symbol, selectedBroker)
    }
    return overrideLimitPrice
  })()

  liveLimitRef.current = limitPrice
  liveStrikeRef.current = resolvedStrike
  liveRightRef.current = right

  const autoQty = useMemo(() => {
    if (!limitPrice || capitalNum <= 0) return 1
    return calcMaxContracts(capitalNum, limitPrice, state.symbol, selectedBroker)
  }, [limitPrice, capitalNum, state.symbol, selectedBroker])

  const qty = overrideQty !== null ? overrideQty : (qtyMode === 'auto' ? autoQty : manualQty)
  // actualCost retained for reference in $ profit input snapshot — see comment at line ~517
  const actualCost = limitPrice != null ? calcCost(qty, limitPrice, state.symbol) : 0  // eslint-disable-line @typescript-eslint/no-unused-vars
  const activeProfitPct = customProfit !== '' ? (parseFloat(customProfit) || 0) : state.sellPercentage

  // ── Task 5: Auto-cap manual qty to what capital allows ─────────────────
  // In AUTO mode this is already guaranteed by calcMaxContracts.
  // In MANUAL mode the user can type any number — cap it silently so the
  // backend never sees a qty that would exceed capital, and show the user
  // a clear warning on the QTY card rather than a surprise rejection.
  const maxQtyForCapital = useMemo(() => {
    if (!limitPrice || capitalNum <= 0) return 999
    return calcMaxContracts(capitalNum, limitPrice, state.symbol, selectedBroker)
  }, [limitPrice, capitalNum, state.symbol, selectedBroker])

  // The qty that will actually be submitted — caps manual entry at capital limit
  const effectiveQty = qtyMode === 'manual' && overrideQty === null
    ? Math.min(manualQty, Math.max(1, maxQtyForCapital))
    : qty
  const qtyWasCapped = qtyMode === 'manual' && overrideQty === null && manualQty > maxQtyForCapital

  // Recompute actualCost using effectiveQty so the cost bar and preflight are always consistent
  const effectiveCost = limitPrice != null ? calcCost(effectiveQty, limitPrice, state.symbol) : 0

  // ── $ profit input: "locked dollar intent" ────────────────────────────────
  // When the user types $500, we compute the % immediately in onChange and lock
  // profitDollarInput as "user has expressed a dollar intent". We do NOT
  // re-derive the % from the dollar on every bid tick — that would overwrite the
  // user's intent every 200ms. The DISPLAY of profitDollar (derived from %)
  // naturally follows the live price; the INPUT only updates when the user types.
  //
  // BUG that was here before: a useEffect ran on [profitDollarInput, actualCost]
  // which re-computed the % from the stale dollar on every bid tick, silently
  // overwriting customProfit. Removed entirely — onChange is the only writer.

  const targetPrice = limitPrice != null && activeProfitPct > 0
    ? snapToTickUp(limitPrice * (1 + activeProfitPct / 100), state.symbol, selectedBroker)
    : null
  const profitDollar = targetPrice != null && limitPrice != null
    ? Math.round(calcCost(effectiveQty, targetPrice - limitPrice, state.symbol)) : null

  const bidFlash   = useFlash(liveBid)
  const limitFlash = useFlash(limitPrice)
  const { ageMs: bidAgeMs } = useTickAge(liveBid)

  // ── Compute buy-block reason — shown on button, never surprises ────────
  // Priority order: most critical blocking reason first.
  // If non-null, the BUY button shows this reason instead of "Select Strike"
  // and stays disabled. User always knows exactly what to fix.
  //
  // FEED STALENESS POLICY:
  //   warn  (amber badge on button)  : > 10s  — feed slow but usable
  //   block (button disabled + text) : > 60s  — feed genuinely dead
  //   ES/NQ options on quiet strikes tick every 10–25s normally, so 8s was
  //   far too aggressive and blocked real orders on good feeds.
  const FEED_WARN_MS  = 10_000   // show age on button, still tradeable
  const FEED_BLOCK_MS = 60_000   // genuinely stale — block until feed recovers

  const feedIsBlocked = bidAgeMs > FEED_BLOCK_MS && liveBid != null
  const feedIsWarning = !feedIsBlocked && bidAgeMs > FEED_WARN_MS && liveBid != null

  const buyBlockReason: string | null = (() => {
    if (disabled) return null // parent disabled — no inline reason needed (kill switch etc.)
    if (resolvedStrike == null) return null // "Select Strike" default handled separately
    if (limitPrice == null) return 'No price — select strike'
    if (feedIsBlocked) return `Feed stale (${Math.round(bidAgeMs / 1000)}s) — check connection`
    if (effectiveQty < 1) return 'Qty < 1'
    if (capitalNum > 0 && effectiveCost > capitalNum)
      return `Cost $${effectiveCost.toLocaleString('en-US', { maximumFractionDigits: 0 })} > capital $${capitalNum.toLocaleString('en-US', { maximumFractionDigits: 0 })}`
    return null
  })()

  const canTrade = resolvedStrike != null && limitPrice != null && !disabled && buyBlockReason === null

  // ── REQ-8: Optimistic BUY button state (instant visual feedback) ──
  // Tracks: idle → sending (on click) → idle when the order request settles
  // (the promise onBuy returns resolves or rejects). No timer: a slow POST keeps
  // the button busy and disabled for as long as it is in flight (KIRO-06 #8 —
  // a fixed 1.5 s reset re-enabled it mid-request). Errors are shown by the page.
  // Prevents double-click and gives <50ms visual confirmation the click registered.
  const [buyState, setBuyState] = useState<'idle' | 'sending' | 'sent'>('idle')
  const buyInFlightRef = useRef(false) // sync guard: a 2nd click before re-render is ignored too

  const handleBuy = () => {
    const clickStrike = liveStrikeRef.current
    const clickRight = liveRightRef.current
    const clickLimit = liveLimitRef.current
    if (!canTrade || clickStrike == null || clickLimit == null) return
    if (buyState === 'sending' || buyInFlightRef.current) return // prevent double-click

    // Instant state flip — <1ms, pure JS
    buyInFlightRef.current = true
    setBuyState('sending')
    const buySettled = () => {
      buyInFlightRef.current = false
      setBuyState('idle')
    }

    let pending: void | Promise<unknown>
    try {
      const cost = effectiveCost
      const tgtPrice = targetPrice ?? parseFloat((clickLimit * (1 + activeProfitPct / 100)).toFixed(2))
      const profit = profitDollar ?? Math.round(calcCost(effectiveQty, tgtPrice - clickLimit, state.symbol))
      toast.info(`🖐️ PRE-TRADE CALC\n${state.symbol} ${clickStrike} ${clickRight}\nQty: ${effectiveQty}ct × $${clickLimit.toFixed(2)}\nCost: $${cost.toLocaleString('en-US', { maximumFractionDigits: 0 })}\nTarget: +${activeProfitPct}% → $${tgtPrice.toFixed(2)}\nProfit: $${profit.toLocaleString()}`)
      sendPreTradeAlert({ symbol: state.symbol, strike: clickStrike, right: clickRight, quantity: effectiveQty, entry_price: clickLimit, target_price: tgtPrice, profit_pct: activeProfitPct, cost, capital: capitalNum }).catch(() => {})
      pending = onBuy({ strike: clickStrike, right: clickRight, limitPrice: clickLimit, quantity: effectiveQty, sellPercentage: activeProfitPct, orderType: state.orderType })
    } catch (err) {
      buySettled() // a synchronous throw must not leave the button stuck busy
      throw err
    }
    // Resolve and reject both end the busy state; the page owns the error display.
    void Promise.resolve(pending).then(buySettled, buySettled)
  }

  const rightColor = right === 'C' ? '#4ade80' : '#f87171'
  const rightLabel = right === 'C' ? 'CALL' : 'PUT'
  const capPct = capitalNum > 0 ? Math.min(100, (effectiveCost / capitalNum) * 100) : 0
  const capColor = capPct > 95 ? '#f87171' : capPct > 80 ? '#fbbf24' : '#4ade80'
  const actualDelta = liveDelta != null ? Math.abs(liveDelta) : null
  const deltaTarget = parseFloat(targetDelta) || 0
  // delta drift warning threshold: show ⚠ when drift > 0.05
  const deltaDrift = actualDelta != null ? Math.abs(actualDelta - deltaTarget) : 0

  return (
    <div style={{
      background: 'linear-gradient(180deg, #0d1a2e 0%, #080f1a 100%)',
      border: `1px solid ${rightColor}30`,
      borderRadius: 10,
      padding: '6px 8px 4px',
      fontFamily: MONO,
      display: 'flex',
      flexDirection: 'column',
      flex: 1,
      minHeight: 0,
      gap: 4,
      overflowY: 'auto',
      overflowX: 'hidden',
    }}>

      {/* ══════════════════════════════════════════════════════
          ROW 1 — CALL / PUT  +  ⇄ FLIP  +  STRIKE DISPLAY
          ══════════════════════════════════════════════════════ */}
      <div style={{ display: 'flex', gap: 6, alignItems: 'stretch' }}>

        {/* CALL / PUT — tall pill tabs */}
        <div style={{ display: 'flex', flexDirection: 'column', borderRadius: 7, overflow: 'hidden', border: '1px solid #1e293b', flexShrink: 0 }}>
          {(['C', 'P'] as const).map((r) => {
            const active = right === r
            const col = r === 'C' ? '#4ade80' : '#f87171'
            return (
              <button key={r} type="button" onClick={() => {
                setRight(r)
                if (strikeMode === 'chain') { setStrikeMode('delta'); setManualStrike(''); setOverrideLimitPrice(null); setOverrideIsManual(false); setChainPriceType(null) }
              }} style={{
                flex: 1, padding: '0 18px', border: 'none',
                borderBottom: r === 'C' ? '1px solid #1e293b' : 'none',
                background: active ? `${col}20` : 'transparent',
                color: active ? col : '#334155',
                fontWeight: 900, fontSize: 12, fontFamily: MONO,
                cursor: 'pointer', letterSpacing: '1px',
                transition: 'all 0.1s',
              }}>
                {r === 'C' ? 'CALL' : 'PUT'}
              </button>
            )
          })}
        </div>

        {/* ⇄ FLIP button — instantly switches C↔P on the same delta target */}
        <button
          type="button"
          title={`Flip to ${right === 'C' ? 'PUT' : 'CALL'} (same Δ${targetDelta})`}
          onClick={() => {
            const newRight = right === 'C' ? 'P' : 'C'
            setRight(newRight)
            // Always go back to delta mode on flip so the strike auto-resolves
            // to the same delta on the opposite side — chain/manual overrides
            // belong to a specific contract, not reusable across C↔P.
            setStrikeMode('delta')
            setManualStrike('')
            setOverrideLimitPrice(null)
            setOverrideIsManual(false)
            setChainPriceType(null)
          }}
          style={{
            width: 28, borderRadius: 7, border: '1px solid rgba(148,163,184,0.25)',
            background: 'rgba(148,163,184,0.06)',
            color: '#64748b',
            fontSize: 16, cursor: 'pointer', fontFamily: MONO, padding: 0, flexShrink: 0,
            display: 'flex', alignItems: 'center', justifyContent: 'center',
            transition: 'all 0.1s',
          }}
          onMouseEnter={e => {
            const el = e.currentTarget
            el.style.borderColor = right === 'C' ? 'rgba(248,113,113,0.5)' : 'rgba(74,222,128,0.5)'
            el.style.color = right === 'C' ? '#f87171' : '#4ade80'
            el.style.background = right === 'C' ? 'rgba(248,113,113,0.10)' : 'rgba(74,222,128,0.10)'
          }}
          onMouseLeave={e => {
            const el = e.currentTarget
            el.style.borderColor = 'rgba(148,163,184,0.25)'
            el.style.color = '#64748b'
            el.style.background = 'rgba(148,163,184,0.06)'
          }}
        >
          ⇄
        </button>

        {/* STRIKE — large prominent card */}
        <div style={{
          flex: 1, display: 'flex', flexDirection: 'column', justifyContent: 'center',
          background: `${rightColor}08`, border: `1px solid ${rightColor}25`,
          borderRadius: 7, padding: '6px 10px', minWidth: 0, position: 'relative',
        }}>
          {/* Strike number */}
          <div style={{ display: 'flex', alignItems: 'baseline', gap: 6 }}>
            {strikeMode === 'delta' ? (
              <span style={{ fontSize: 26, fontWeight: 900, color: rightColor, fontFamily: MONO, lineHeight: 1, letterSpacing: '-0.5px' }}>
                {resolvedStrike ?? '—'}
              </span>
            ) : (
              <input
                type="number" step={5} value={manualStrike}
                onChange={(e) => { setManualStrike(e.target.value); setStrikeMode('manual'); setOverrideLimitPrice(null); setOverrideIsManual(false); setChainPriceType(null) }}
                onFocus={(e) => e.currentTarget.select()}
                placeholder="Strike"
                style={{
                  fontSize: 26, fontWeight: 900, color: strikeMode === 'chain' ? '#c9a84c' : rightColor,
                  fontFamily: MONO, lineHeight: 1, background: 'transparent', border: 'none',
                  outline: 'none', width: 110, padding: 0,
                }}
              />
            )}
            {strikeMode === 'chain' && <span style={{ fontSize: 9, color: '#c9a84c', fontWeight: 700 }}>⛓ CHAIN</span>}
            {isStale && <span style={{ fontSize: 8, color: '#fbbf24', fontWeight: 700, background: 'rgba(251,191,36,0.12)', border: '1px solid rgba(251,191,36,0.3)', borderRadius: 3, padding: '1px 5px' }}>STALE</span>}
            {/* Tick-age badge — turns amber > 1s, red > 3s, so dead feeds
                are obvious before placing an order */}
            {liveBid != null && (() => {
              const ageS = bidAgeMs / 1000
              // Color thresholds calibrated for option chain tick frequency:
              // ES/NQ options on quiet strikes tick every 10-25s normally.
              // green: < 5s (fresh), amber: 5-60s (normal slow), red: > 60s (dead feed)
              const tone = ageS < 5  ? { c: '#4ade80', bg: 'rgba(74,222,128,0.12)', b: 'rgba(74,222,128,0.35)', dot: '#4ade80' }
                          : ageS < 60 ? { c: '#fbbf24', bg: 'rgba(251,191,36,0.12)', b: 'rgba(251,191,36,0.35)', dot: '#fbbf24' }
                          : { c: '#f87171', bg: 'rgba(248,113,113,0.12)', b: 'rgba(248,113,113,0.4)', dot: '#f87171' }
              const label = ageS < 5 ? 'LIVE' : ageS < 60 ? `${ageS.toFixed(1)}s` : `${(ageS / 60).toFixed(0)}m`
              return (
                <span title={`Last bid tick ${ageS.toFixed(1)}s ago`} style={{
                  fontSize: 8, color: tone.c, fontWeight: 800,
                  background: tone.bg, border: `1px solid ${tone.b}`,
                  borderRadius: 3, padding: '1px 5px',
                  display: 'inline-flex', alignItems: 'center', gap: 3,
                }}>
                  <span style={{
                    display: 'inline-block', width: 5, height: 5, borderRadius: '50%',
                    background: tone.dot,
                    animation: ageS < 5 ? 'tick-pulse 1s ease-in-out infinite' : 'none',
                  }} />
                  {label}
                </span>
              )
            })()}
          </div>
          {/* Delta info row */}
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginTop: 2 }}>
            <span style={{ fontSize: 9, color: '#475569', fontWeight: 600 }}>Δ target</span>
            <span style={{ fontSize: 10, color: '#7dd3fc', fontWeight: 800 }}>{targetDelta}</span>
            {actualDelta != null && (
              <>
                <span style={{ fontSize: 9, color: '#334155' }}>→</span>
                <span style={{ fontSize: 10, fontWeight: 800, color: deltaDrift > 0.05 ? '#fbbf24' : '#64748b' }}>
                  {deltaDrift > 0.05 ? '⚠ ' : ''}{actualDelta.toFixed(3)}
                </span>
              </>
            )}
          </div>
        </div>

        {/* Toggle Δ / ✎ */}
        <button type="button" onClick={() => {
          if (strikeMode === 'delta') { setStrikeMode('manual'); setManualStrike(String(resolvedStrike || '')) }
          else { setStrikeMode('delta'); setManualStrike(''); setOverrideLimitPrice(null); setOverrideIsManual(false); setChainPriceType(null) }
        }} style={{
          width: 32, borderRadius: 7, border: `1px solid ${strikeMode === 'delta' ? 'rgba(125,211,252,0.3)' : 'rgba(201,168,76,0.4)'}`,
          background: strikeMode === 'delta' ? 'rgba(125,211,252,0.07)' : 'rgba(201,168,76,0.1)',
          color: strikeMode === 'delta' ? '#7dd3fc' : '#c9a84c',
          fontSize: 14, cursor: 'pointer', fontFamily: MONO, padding: 0, flexShrink: 0,
          display: 'flex', alignItems: 'center', justifyContent: 'center',
        }}>
          {strikeMode === 'delta' ? '✎' : 'Δ'}
        </button>
      </div>

      {/* ══════════════════════════════════════════════════════
          ROW 2 — DELTA PRESETS (when in delta mode)
          ══════════════════════════════════════════════════════ */}
      {strikeMode === 'delta' && (
        <div style={{ display: 'flex', gap: 4 }}>
          {DELTA_PRESETS.map((d) => {
            const active = Math.abs(parseFloat(targetDelta) - d) < 0.001
            // Check if this preset resolves to the same strike as the active one
            const rows = snapshot ? (right === 'C' ? snapshot.calls : snapshot.puts) : []
            const thisRow = findClosestDeltaRow(rows, d)
            const activeRow = deltaResolvedRow
            const sameAsActive = !active && activeRow && thisRow && thisRow.strike === activeRow.strike
            return (
              <button key={d} type="button"
                onClick={() => { setTargetDelta(String(d)); setStrikeMode('delta'); setManualStrike(''); setOverrideLimitPrice(null); setOverrideIsManual(false); setChainPriceType(null) }}
                title={thisRow ? `→ ${thisRow.strike} (Δ ${Math.abs(thisRow.delta ?? 0).toFixed(3)})` : ''}
                style={{
                  flex: 1, padding: '5px 0', borderRadius: 5,
                  border: active ? `1px solid ${rightColor}80` : sameAsActive ? `1px solid rgba(251,191,36,0.4)` : '1px solid #1e293b',
                  background: active ? `${rightColor}18` : sameAsActive ? 'rgba(251,191,36,0.06)' : 'rgba(255,255,255,0.03)',
                  color: active ? rightColor : sameAsActive ? '#fbbf24' : '#475569',
                  fontWeight: active ? 900 : 500, fontSize: 11, fontFamily: MONO, cursor: 'pointer',
                  transition: 'all 0.1s',
                  opacity: sameAsActive ? 0.7 : 1,
                }}>
                {d.toFixed(2)}
                {sameAsActive && <span style={{ fontSize: 7, display: 'block', color: '#fbbf24', marginTop: 1 }}>same</span>}
              </button>
            )
          })}
        </div>
      )}

      {/* ══════════════════════════════════════════════════════
          ROW 3 — BID | ENTRY | TARGET  (live commit ledger — the canonical
          source of truth for what will submit)
          ══════════════════════════════════════════════════════ */}
      <div style={{
        display: 'grid', gridTemplateColumns: '1fr auto 1fr auto 1fr', gap: 4,
        alignItems: 'stretch',
        background: canTrade && limitPrice != null
          ? 'linear-gradient(90deg, rgba(74,222,128,0.03) 0%, rgba(201,168,76,0.05) 50%, rgba(74,222,128,0.03) 100%)'
          : 'transparent',
        border: canTrade && limitPrice != null ? '1px solid rgba(201,168,76,0.25)' : '1px solid transparent',
        borderRadius: 7,
        padding: '0',
      }}>

        {/* BID */}
        <div style={{
          background: 'rgba(74,222,128,0.06)', border: '1px solid rgba(74,222,128,0.22)',
          borderRadius: 7, padding: '8px 6px', textAlign: 'center',
        }}>
          <div style={{ fontSize: 8, color: '#6ee7b7', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 4 }}>BID</div>
          <div style={{ fontSize: 22, fontWeight: 900, color: bidFlash || '#86efac', transition: 'color 0.15s', lineHeight: 1, fontFamily: MONO }}>
            {liveBid != null ? liveBid.toFixed(2) : '—'}
          </div>
          {liveAsk != null && liveBid != null && (() => {
            const spread = liveAsk - liveBid
            const mid = (liveAsk + liveBid) / 2
            const spreadPctOfMid = mid > 0 ? (spread / mid) * 100 : 0
            // Wide spread heuristic: > 5% of mid is meaningfully wide for 0DTE.
            // Highlight red so the scalper knows slippage risk before clicking BUY.
            const wide = spreadPctOfMid >= 5
            const color = wide ? '#f87171' : '#334155'
            return (
              <div style={{ fontSize: 8, color, marginTop: 3, fontWeight: wide ? 800 : 400 }}
                   title={`Spread $${spread.toFixed(2)} (${spreadPctOfMid.toFixed(1)}% of mid)${wide ? ' — wide!' : ''}`}>
                ask {liveAsk.toFixed(2)}
                <span style={{ marginLeft: 4, color }}>· sp ${spread.toFixed(2)}{wide ? ' ⚠' : ''}</span>
              </div>
            )
          })()}
        </div>

        {/* arrow */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', color: '#334155', fontSize: 12, fontWeight: 800 }}>→</div>

        {/* ENTRY = LIMIT — clickable to modify, shows discount applied */}
        <div
          onClick={() => { setModifyInitialPrice(limitPrice?.toFixed(2) ?? ''); setModifyInitialQty(String(qty)); setShowModifyDialog(true) }}
          style={{
            background: strikeMode === 'chain' ? 'rgba(201,168,76,0.12)' : 'rgba(201,168,76,0.08)',
            border: `1.5px solid ${strikeMode === 'chain' ? 'rgba(201,168,76,0.55)' : overrideLimitPrice !== null ? 'rgba(201,168,76,0.55)' : 'rgba(201,168,76,0.4)'}`,
            borderRadius: 7, padding: '8px 6px', textAlign: 'center', cursor: 'pointer',
            position: 'relative',
          }}
          title="Click to modify entry price">
          <div style={{ fontSize: 8, color: '#e2c87a', fontWeight: 800, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 4 }}>
            {strikeMode === 'chain' ? '⛓ ENTRY' : overrideLimitPrice !== null ? '✎ ENTRY' : 'ENTRY'}
            {discountPctNum > 0 && <span style={{ color: '#f87171', marginLeft: 3 }}>−{discountPctNum}%</span>}
          </div>
          <div style={{ fontSize: 22, fontWeight: 900, color: limitFlash || '#e2c87a', transition: 'color 0.15s', lineHeight: 1, fontFamily: MONO }}>
            {limitPrice != null ? limitPrice.toFixed(2) : '—'}
          </div>
          {liveBid != null && limitPrice != null && discountPctNum > 0 && (
            <div style={{ fontSize: 8, color: '#475569', marginTop: 3 }}>bid → entry</div>
          )}
        </div>

        {/* arrow */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', color: '#334155', fontSize: 12, fontWeight: 800 }}>→</div>

        {/* TARGET — live, derived from entry × (1 + active%) */}
        <div style={{
          background: targetPrice != null ? 'rgba(74,222,128,0.06)' : 'rgba(255,255,255,0.02)',
          border: `1px solid ${targetPrice != null ? 'rgba(74,222,128,0.28)' : '#1e293b'}`,
          borderRadius: 7, padding: '8px 6px', textAlign: 'center',
        }}>
          <div style={{ fontSize: 8, color: targetPrice != null ? '#6ee7b7' : '#334155', fontWeight: 800, textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 4 }}>
            TARGET {activeProfitPct > 0 ? `+${activeProfitPct}%` : ''}
          </div>
          <div style={{ fontSize: 22, fontWeight: 900, color: targetPrice != null ? '#4ade80' : '#334155', lineHeight: 1, fontFamily: MONO }}>
            {targetPrice != null ? targetPrice.toFixed(2) : '—'}
          </div>
          {profitDollar != null && profitDollar > 0 && (
            <div style={{ fontSize: 8, color: '#4ade80', fontWeight: 700, marginTop: 3 }}>+${profitDollar.toLocaleString()}</div>
          )}
        </div>
      </div>

      {/* ══════════════════════════════════════════════════════
          ROW 4 — DISCOUNT pills
          ══════════════════════════════════════════════════════ */}
      <div style={{ display: 'flex', gap: 4, alignItems: 'center' }}>
        <span style={{ fontSize: 8, color: '#334155', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px', flexShrink: 0, marginRight: 2 }}>DISC</span>
        {DISCOUNT_PCT_PRESETS.map((d) => {
          const active = Math.abs(parseFloat(discountPct) - d) < 0.01
          return (
            <button key={d} type="button" onClick={() => { setDiscountPct(String(d)); setCustomDiscountInput('') }}
              style={{
                flex: 1, padding: '5px 0', borderRadius: 5,
                border: active ? '1px solid rgba(248,113,113,0.6)' : '1px solid #1e293b',
                background: active ? 'rgba(248,113,113,0.15)' : 'rgba(255,255,255,0.03)',
                color: active ? '#f87171' : '#475569',
                fontWeight: active ? 900 : 500, fontSize: 10, fontFamily: MONO, cursor: 'pointer',
              }}>
              {d === 0 ? 'None' : `${d}%`}
            </button>
          )
        })}
        {/* Custom discount input */}
        {(() => {
          const isCustom = !DISCOUNT_PCT_PRESETS.some(d => Math.abs(parseFloat(discountPct) - d) < 0.01)
          return (
            <input
              type="text"
              inputMode="decimal"
              placeholder="%"
              value={customDiscountInput}
              onChange={(e) => {
                const raw = e.target.value
                // only allow digits and a single dot
                if (raw !== '' && !/^\d*\.?\d*$/.test(raw)) return
                setCustomDiscountInput(raw)
                const num = parseFloat(raw)
                if (!isNaN(num) && num >= 0 && num < 100) {
                  setDiscountPct(String(num))
                }
              }}
              onFocus={(e) => {
                const isCurrentlyCustom = !DISCOUNT_PCT_PRESETS.some(d => Math.abs(parseFloat(discountPct) - d) < 0.01)
                if (isCurrentlyCustom) setCustomDiscountInput(discountPct)
                e.currentTarget.select()
              }}
              onBlur={() => {
                const num = parseFloat(customDiscountInput)
                if (customDiscountInput === '' || isNaN(num)) {
                  setCustomDiscountInput('')
                  setDiscountPct('0')
                }
              }}
              style={{
                width: 36, padding: '4px 4px', borderRadius: 5, textAlign: 'center',
                border: isCustom ? '1px solid rgba(248,113,113,0.6)' : '1px solid #1e293b',
                background: isCustom ? 'rgba(248,113,113,0.15)' : 'rgba(255,255,255,0.03)',
                color: isCustom ? '#f87171' : '#475569',
                fontWeight: isCustom ? 900 : 500, fontSize: 10, fontFamily: MONO,
                outline: 'none',
              }}
            />
          )
        })()}
      </div>

      {/* ══════════════════════════════════════════════════════
          ROW 5 — CAPITAL  +  QUANTITY  (large, always visible)
          ══════════════════════════════════════════════════════ */}
      <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 5 }}>

        {/* Capital card */}
        <div style={{
          background: 'rgba(148,163,184,0.04)', border: '1px solid #1e293b',
          borderRadius: 7, padding: '5px 10px',
        }}>
          <div style={{ fontSize: 8, color: '#475569', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.6px', marginBottom: 2 }}>CAPITAL</div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
            <span style={{ fontSize: 11, color: '#475569', fontWeight: 700 }}>$</span>
            <input
              type="number" min={100} step={500} value={capital}
              onChange={(e) => { setCapital(e.target.value); setQtyMode('auto') }}
              onFocus={(e) => e.currentTarget.select()}
              style={{
                flex: 1, background: 'transparent', border: 'none', outline: 'none',
                color: '#94a3b8', fontSize: 16, fontWeight: 800, fontFamily: MONO, padding: 0,
                width: '100%',
              }}
            />
          </div>
          {/* Cost bar */}
          {capitalNum > 0 && effectiveCost > 0 && (
            <div style={{ marginTop: 5 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 2 }}>
                <span style={{ fontSize: 8, color: '#334155' }}>cost</span>
                <span style={{ fontSize: 9, fontWeight: 800, color: effectiveCost > capitalNum ? '#f87171' : capColor, fontFamily: MONO }}>
                  ${effectiveCost.toLocaleString('en-US', { maximumFractionDigits: 0 })} <span style={{ color: capColor }}>{capPct.toFixed(0)}%</span>
                </span>
              </div>
              <div style={{ height: 3, background: '#1e293b', borderRadius: 2, overflow: 'hidden' }}>
                <div style={{ height: '100%', width: `${capPct}%`, background: capColor, borderRadius: 2, transition: 'width 0.2s, background 0.2s' }} />
              </div>
            </div>
          )}
        </div>

        {/* Quantity card — always large and visible */}
        <div style={{
          background: qtyMode === 'manual' ? 'rgba(201,168,76,0.07)' : 'rgba(125,211,252,0.06)',
          border: `1px solid ${qtyMode === 'manual' ? 'rgba(201,168,76,0.35)' : 'rgba(125,211,252,0.25)'}`,
          borderRadius: 7, padding: '5px 10px',
        }}>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 2 }}>
            <span style={{ fontSize: 8, color: '#475569', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.6px' }}>QTY</span>
            <button type="button"
              onClick={() => { setQtyMode(qtyMode === 'auto' ? 'manual' : 'auto'); if (qtyMode === 'auto') setManualQty(autoQty) }}
              style={{
                fontSize: 7, padding: '2px 6px', borderRadius: 3,
                border: `1px solid ${qtyMode === 'auto' ? 'rgba(125,211,252,0.4)' : 'rgba(201,168,76,0.4)'}`,
                background: qtyMode === 'auto' ? 'rgba(125,211,252,0.1)' : 'rgba(201,168,76,0.1)',
                color: qtyMode === 'auto' ? '#7dd3fc' : '#c9a84c',
                fontFamily: MONO, cursor: 'pointer', fontWeight: 800,
              }}>
              {qtyMode === 'auto' ? 'AUTO' : 'MAN'}
            </button>
          </div>
          {qtyMode === 'auto' ? (
            <div style={{ display: 'flex', alignItems: 'baseline', gap: 4 }}>
              <span style={{ fontSize: 28, fontWeight: 900, color: '#7dd3fc', fontFamily: MONO, lineHeight: 1 }}>{autoQty}</span>
              <span style={{ fontSize: 9, color: '#334155', fontFamily: MONO }}>×{multiplier}</span>
            </div>
          ) : (
            <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
              <button type="button" onClick={() => setManualQty(Math.max(1, manualQty - 1))}
                style={{ width: 26, height: 26, borderRadius: 5, border: '1px solid #1e293b', background: '#0b1120', color: '#94a3b8', fontWeight: 900, fontSize: 14, cursor: 'pointer', padding: 0, fontFamily: MONO }}>−</button>
              <input type="number" min={1} step={1} value={manualQty}
                onChange={(e) => setManualQty(Math.max(1, parseInt(e.target.value) || 1))}
                onFocus={(e) => e.currentTarget.select()}
                style={{ width: 44, textAlign: 'center', padding: '2px 0', background: 'transparent', border: 'none', outline: 'none', color: '#c9a84c', fontSize: 22, fontWeight: 900, fontFamily: MONO }} />
              <button type="button" onClick={() => setManualQty(manualQty + 1)}
                style={{ width: 26, height: 26, borderRadius: 5, border: '1px solid #1e293b', background: '#0b1120', color: '#94a3b8', fontWeight: 900, fontSize: 14, cursor: 'pointer', padding: 0, fontFamily: MONO }}>+</button>
              <span style={{ fontSize: 9, color: '#334155', fontFamily: MONO }}>×{multiplier}</span>
            </div>
          )}
          {/* Task 5: Qty capped warning — shown when manual qty exceeds capital */}
          {qtyWasCapped && (
            <div style={{
              marginTop: 3, fontSize: 8, fontWeight: 800, fontFamily: MONO,
              color: '#fbbf24', display: 'flex', alignItems: 'center', gap: 3,
            }}
              title={`Your capital of $${capitalNum.toLocaleString('en-US',{maximumFractionDigits:0})} only fits ${maxQtyForCapital} contracts at $${limitPrice?.toFixed(2)} — submitting ${maxQtyForCapital} instead of ${manualQty}`}
            >
              ⚠ capped {manualQty}→{maxQtyForCapital} (capital)
            </div>
          )}
        </div>
      </div>

      {/* ══════════════════════════════════════════════════════
          ROW 6 — PROFIT TARGET
          ══════════════════════════════════════════════════════ */}
      <div style={{
        background: 'rgba(74,222,128,0.03)', border: '1px solid rgba(74,222,128,0.12)',
        borderRadius: 7, padding: '6px 10px',
      }}>
        {/* Header — emphasises the active % so it can never be misread */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 4 }}>
          <div>
            <span style={{ fontSize: 8, color: '#475569', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.6px' }}>PROFIT TARGET</span>
            {/* Anchor label: makes clear the % applies to premium cost, not capital */}
            {effectiveCost > 0 && (
              <span style={{ fontSize: 7, color: '#334155', fontFamily: MONO, marginLeft: 6 }}>
                on ${effectiveCost.toLocaleString('en-US', { maximumFractionDigits: 0 })} premium
              </span>
            )}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <span style={{
              fontSize: 11, fontFamily: MONO, fontWeight: 900,
              color: activeProfitPct >= 50 ? '#fbbf24' : '#4ade80',
              background: activeProfitPct >= 50 ? 'rgba(251,191,36,0.12)' : 'rgba(74,222,128,0.12)',
              border: `1px solid ${activeProfitPct >= 50 ? 'rgba(251,191,36,0.4)' : 'rgba(74,222,128,0.35)'}`,
              borderRadius: 4, padding: '1px 7px',
              letterSpacing: '0.3px',
            }} title={activeProfitPct >= 50 ? 'High target — verify' : `+${activeProfitPct}% of $${effectiveCost.toLocaleString('en-US',{maximumFractionDigits:0})} premium deployed`}>
              {activeProfitPct >= 50 ? '⚠ ' : ''}+{activeProfitPct}%
            </span>
            {targetPrice != null && limitPrice != null && (
              <span style={{ fontSize: 9, fontFamily: MONO, color: '#4ade80', fontWeight: 800 }}>
                → ${targetPrice.toFixed(2)}
                {profitDollar != null && profitDollar > 0 && (
                  <>
                    <span style={{ color: '#86efac', fontSize: 8, marginLeft: 3 }}>+${profitDollar.toLocaleString()}</span>
                    {/* Show actual % when tick-snap causes >1% drift from intended */}
                    {(() => {
                      const actualPct = Math.round((targetPrice / limitPrice - 1) * 1000) / 10
                      const drift = Math.abs(actualPct - activeProfitPct)
                      if (drift >= 1.0) {
                        return (
                          <span style={{ color: '#fbbf24', fontSize: 7, marginLeft: 3 }}
                                title={`Tick snap: nearest valid target is +${actualPct}% (intended +${activeProfitPct}%)`}>
                            ={actualPct}%
                          </span>
                        )
                      }
                      return null
                    })()}
                  </>
                )}
              </span>
            )}
          </div>
        </div>

        {/* Preset buttons */}
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(6, 1fr)', gap: 3, marginBottom: 4 }}>
          {PROFIT_PRESETS.map((pct) => {
            const customPctNum = customProfit !== '' ? (parseFloat(customProfit) || -1) : -1
            const active = profitDollarInput === '' && ((customProfit === '' && state.sellPercentage === pct) || (customProfit !== '' && Math.abs(customPctNum - pct) < 0.01))
            return (
              <button key={pct} type="button"
                onClick={() => { onStateChange({ sellPercentage: pct }); setCustomProfit(''); setProfitDollarInput('') }}
                style={{
                  padding: '4px 0', borderRadius: 5,
                  border: active ? '1px solid #4ade8099' : '1px solid #1e293b',
                  background: active ? 'rgba(74,222,128,0.16)' : 'rgba(255,255,255,0.03)',
                  color: active ? '#4ade80' : '#475569',
                  fontWeight: active ? 900 : 500, fontSize: 10, fontFamily: MONO, cursor: 'pointer',
                }}>
                {pct}%
              </button>
            )
          })}
        </div>

        {/* Dual input: % and $ */}
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 5 }}>
          {/* % input */}
          <div style={{
            display: 'flex', alignItems: 'center', gap: 5,
            background: 'rgba(74,222,128,0.06)', border: '1px solid rgba(74,222,128,0.28)',
            borderRadius: 6, padding: '5px 8px',
          }}>
            <span style={{ fontSize: 10, color: '#4ade80', fontWeight: 800, flexShrink: 0 }}>%</span>
            <input type="number" min={0} max={500} step={1}
              value={(() => {
                // Always display rounded to 1 decimal — no ugly 47.267823 from $ conversion
                const src = customProfit !== '' ? customProfit : (state.sellPercentage > 0 ? String(state.sellPercentage) : '')
                if (src === '') return ''
                const n = parseFloat(src)
                return isNaN(n) ? src : String(Math.round(n * 10) / 10)
              })()}
              onFocus={(e) => { if (customProfit === '' && state.sellPercentage > 0) setCustomProfit(String(state.sellPercentage)); e.currentTarget.select() }}
              onChange={(e) => {
                const raw = e.target.value
                setCustomProfit(raw)
                setProfitDollarInput('')  // clear $ when user types %
                const n = parseFloat(raw)
                if (!isNaN(n) && n >= 0) onStateChange({ sellPercentage: n })
              }}
              placeholder="0"
              style={{ flex: 1, background: 'transparent', border: 'none', outline: 'none', color: '#4ade80', fontSize: 16, fontWeight: 900, fontFamily: MONO, padding: 0, width: '100%', minWidth: 0 }}
            />
          </div>
          {/* $ input — profit in dollars on the actual premium deployed */}
          <div style={{
            display: 'flex', alignItems: 'center', gap: 5,
            background: effectiveCost > 0 ? 'rgba(201,168,76,0.06)' : 'rgba(255,255,255,0.02)',
            border: `1px solid ${effectiveCost > 0 ? 'rgba(201,168,76,0.28)' : '#1e293b'}`,
            borderRadius: 6, padding: '5px 8px',
            cursor: effectiveCost > 0 ? 'text' : 'not-allowed',
          }}
          title={effectiveCost > 0 && activeProfitPct > 0
            ? `${activeProfitPct}% of $${effectiveCost.toLocaleString('en-US',{maximumFractionDigits:0})} premium = $${Math.round(effectiveCost * activeProfitPct / 100).toLocaleString()} profit\nCapital deployed: $${effectiveCost.toLocaleString('en-US',{maximumFractionDigits:0})} of $${capitalNum.toLocaleString('en-US',{maximumFractionDigits:0})} available`
            : ''}
          >
            <span style={{ fontSize: 10, color: effectiveCost > 0 ? '#c9a84c' : '#334155', fontWeight: 800, flexShrink: 0 }}>$</span>
            <input type="number" min={0} step={10}
              value={profitDollarInput !== '' ? profitDollarInput : (profitDollar != null && profitDollar > 0 ? String(profitDollar) : '')}
              onFocus={(e) => {
                // Snapshot current profitDollar so user sees the live value on focus
                if (profitDollarInput === '' && profitDollar != null && profitDollar > 0)
                  setProfitDollarInput(String(profitDollar))
                e.currentTarget.select()
              }}
              onChange={(e) => {
                const raw = e.target.value
                setProfitDollarInput(raw)
                // Snapshot effectiveCost at this exact moment — do NOT depend on
                // the reactive value which changes every bid tick
                const costNow = effectiveCost
                const dollars = parseFloat(raw)
                if (!isNaN(dollars) && dollars >= 0 && costNow > 0) {
                  // Round to 1 decimal so % reads cleanly (e.g. 20.7% not 20.67823%)
                  const pct = Math.round(profitDollarsToPct(dollars, costNow) * 10) / 10
                  setCustomProfit(String(pct))
                  onStateChange({ sellPercentage: pct })
                }
              }}
              onBlur={() => {
                // Only clear if the input is empty or zero — keep valid $ amounts visible
                const dollars = parseFloat(profitDollarInput)
                if (isNaN(dollars) || dollars <= 0) setProfitDollarInput('')
              }}
              disabled={effectiveCost <= 0}
              placeholder={effectiveCost > 0 ? `${Math.round(effectiveCost * 0.06).toLocaleString()}` : '—'}
              style={{ flex: 1, background: 'transparent', border: 'none', outline: 'none', color: effectiveCost > 0 ? '#c9a84c' : '#334155', fontSize: 16, fontWeight: 900, fontFamily: MONO, padding: 0, width: '100%', minWidth: 0, cursor: effectiveCost > 0 ? 'text' : 'not-allowed' }}
            />
          </div>
        </div>
      </div>

      {/* ══════════════════════════════════════════════════════
          ROW 7 — TRG + LMT/MKT + BUY
          ══════════════════════════════════════════════════════ */}
      <div style={{ display: 'grid', gridTemplateColumns: 'auto auto 1fr', gap: 5, alignItems: 'stretch', marginTop: 'auto' }}>

        {/* TRG toggle */}
        <button type="button" onClick={() => onStateChange({ trgMode: !state.trgMode })}
          style={{
            padding: '0 12px', borderRadius: 7,
            border: state.trgMode ? '1px solid rgba(201,168,76,0.55)' : '1px solid #1e293b',
            background: state.trgMode ? 'rgba(201,168,76,0.14)' : 'transparent',
            color: state.trgMode ? '#c9a84c' : '#334155',
            fontWeight: 900, fontSize: 10, fontFamily: MONO, cursor: 'pointer', whiteSpace: 'nowrap',
          }}>
          {state.trgMode ? '● TRG' : 'TRG'}
        </button>

        {/* LMT / MKT */}
        <div style={{ display: 'flex', borderRadius: 7, overflow: 'hidden', border: '1px solid #1e293b' }}>
          {(['limit', 'market'] as const).map((t) => (
            <button key={t} type="button" onClick={() => onStateChange({ orderType: t })}
              style={{
                padding: '0 10px', border: 'none',
                borderRight: t === 'limit' ? '1px solid #1e293b' : 'none',
                background: state.orderType === t ? 'rgba(148,163,184,0.14)' : 'transparent',
                color: state.orderType === t ? '#94a3b8' : '#334155',
                fontWeight: 800, fontSize: 10, fontFamily: MONO, cursor: 'pointer',
              }}>
              {t === 'limit' ? 'LMT' : 'MKT'}
            </button>
          ))}
        </div>

        {/* BUY button — tall, unmissable, shows live entry × qty */}
        <button type="button" disabled={!canTrade || buyState === 'sending'} onClick={handleBuy}
          style={{
            padding: '10px 0', borderRadius: 8,
            border: buyState === 'sending'
              ? '2px solid rgba(125,211,252,0.6)'
              : canTrade
                ? selectedBroker && selectedBroker !== 'ibkr'
                  ? '2px solid rgba(34,197,94,0.75)'  /* Tradier green */
                  : '2px solid rgba(74,222,128,0.75)'
                : '1px solid #1e293b',
            background: buyState === 'sending'
              ? 'linear-gradient(180deg, rgba(125,211,252,0.20) 0%, rgba(56,189,248,0.30) 100%)'
              : canTrade
                ? selectedBroker && selectedBroker !== 'ibkr'
                  ? 'linear-gradient(180deg, rgba(34,197,94,0.25) 0%, rgba(22,163,74,0.40) 100%)'  /* Tradier */
                  : 'linear-gradient(180deg, rgba(74,222,128,0.30) 0%, rgba(34,197,94,0.42) 100%)'
                : '#0b1120',
            color: buyState === 'sending' ? '#7dd3fc' : canTrade ? '#4ade80' : '#334155',
            fontWeight: 900, fontFamily: MONO,
            cursor: buyState === 'sending' ? 'wait' : canTrade ? 'pointer' : 'not-allowed',
            transition: 'all 0.1s',
            boxShadow: buyState === 'sending'
              ? '0 0 20px rgba(125,211,252,0.15)'
              : canTrade ? '0 0 24px rgba(74,222,128,0.22)' : 'none',
            display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center',
            lineHeight: 1.1,
            minHeight: 48,
          }}>
          {buyState === 'sending' ? (
            <span style={{ fontSize: 14, letterSpacing: '2px', textTransform: 'uppercase', animation: 'tick-pulse 0.8s ease-in-out infinite' }}>
              ⚡ SENDING...
            </span>
          ) : canTrade && limitPrice != null ? (
            <>
              <span style={{ fontSize: 15, letterSpacing: '2px', textTransform: 'uppercase' }}>
                BUY {effectiveQty} @ ${limitPrice.toFixed(2)}
              </span>
              <span style={{ fontSize: 8, fontWeight: 700, marginTop: 2, letterSpacing: '0.4px',
                color: feedIsWarning ? '#fbbf24' : '#86efac' }}>
                {feedIsWarning
                  ? `⚠ feed ${Math.round(bidAgeMs / 1000)}s — price may have moved`
                  : `${targetPrice != null ? `→ $${targetPrice.toFixed(2)} (+${activeProfitPct}%)` : ''}${selectedBroker ? ` · ${selectedBroker.toUpperCase()}` : ''}`
                }
              </span>
            </>
          ) : buyBlockReason != null ? (
            <span style={{ fontSize: 11, letterSpacing: '1px', color: '#f87171', fontWeight: 800 }}>
              ⚠ {buyBlockReason}
            </span>
          ) : (
            <span style={{ fontSize: 14, letterSpacing: '2px', textTransform: 'uppercase' }}>Select Strike</span>
          )}
        </button>
      </div>

      {/* ══════════════════════════════════════════════════════
          MODIFY LIMIT DIALOG
          ══════════════════════════════════════════════════════ */}
      <style>{`@keyframes tick-pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.35; } }`}</style>
      {showModifyDialog && (
        <ModifyLimitDialog
          initialPrice={modifyInitialPrice}
          initialQty={modifyInitialQty}
          strike={resolvedStrike}
          rightLabel={rightLabel}
          symbol={state.symbol}
          capital={capital}
          profitPct={activeProfitPct}
          liveBid={liveBid}
          broker={selectedBroker}
          onClose={() => setShowModifyDialog(false)}
          onApply={(finalPrice, newQty) => {
            setOverrideLimitPrice(finalPrice)
            setOverrideIsManual(true)
            setOverrideQty(newQty)
            setQtyMode('manual')
            setShowModifyDialog(false)
          }}
          onApplyAndBuy={(finalPrice, newQty) => {
            // Update panel state so BUY button reflects the new values
            setOverrideLimitPrice(finalPrice)
            setOverrideIsManual(true)
            setOverrideQty(newQty)
            setQtyMode('manual')
            setShowModifyDialog(false)
            // Place the order immediately using dialog values (don't rely on stale refs)
            const clickStrike = liveStrikeRef.current
            const clickRight = liveRightRef.current
            if (clickStrike == null) return
            const tgtPrice = parseFloat((finalPrice * (1 + activeProfitPct / 100)).toFixed(2))
            const cost = calcCost(newQty, finalPrice, state.symbol)
            const profit = Math.round(calcCost(newQty, tgtPrice - finalPrice, state.symbol))
            toast.info(`🖐️ PRE-TRADE CALC\n${state.symbol} ${clickStrike} ${clickRight}\nQty: ${newQty}ct × $${finalPrice.toFixed(2)}\nCost: $${cost.toLocaleString('en-US', { maximumFractionDigits: 0 })}\nTarget: +${activeProfitPct}% → $${tgtPrice.toFixed(2)}\nProfit: $${profit.toLocaleString()}`)
            sendPreTradeAlert({ symbol: state.symbol, strike: clickStrike, right: clickRight, quantity: newQty, entry_price: finalPrice, target_price: tgtPrice, profit_pct: activeProfitPct, cost, capital: capitalNum }).catch(() => {})
            onBuy({ strike: clickStrike, right: clickRight, limitPrice: finalPrice, quantity: newQty, sellPercentage: activeProfitPct, orderType: state.orderType })
          }}
        />
      )}
    </div>
  )
}
