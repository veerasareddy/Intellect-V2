// Trading widgets shared by Manual and Positions (one implementation per concept, L14).
import { Fragment, useState, type ReactNode } from 'react'
import { ChartCandlestick, Lock, RefreshCw, Shield, ShieldAlert, ShieldCheck, ShieldHalf, ShieldOff, User } from 'lucide-react'
import { useTopic } from '../client'
import { VENUE_LABEL } from '../contract/instrument'
import type { OrderView, Policy, PositionView, ReceiptView, SpreadView } from '../contract/live'
import { ConfirmBox, run } from '../app/Shell'
import { useUi } from '../app/store'
import { Bar, Btn, hms, Modal, money, pct, px, signColor, StatusBadge } from '../dna/components'

export const useOrders = () => useTopic<OrderView[]>('orders')
export const usePositions = () => useTopic<PositionView[]>('positions')
export const useSpreads = () => useTopic<SpreadView[]>('spreads')

/** Latest revision of each receipt. */
export function latestReceipts(rs: ReceiptView[]): ReceiptView[] {
  const m = new Map<string, ReceiptView>()
  for (const r of rs) if (!m.has(r.receiptId) || m.get(r.receiptId)!.revision < r.revision) m.set(r.receiptId, r)
  return [...m.values()].sort((a, b) => b.lastExitTs - a.lastExitTs)
}

export function TradeRef({ id, tradeRef }: { id: string; tradeRef: string }) {
  const set = useUi((s) => s.set)
  return <button type="button" className="badge gold mono" onClick={() => set({ timelineTrade: id })} title="Open trade timeline" data-testid={`trade-ref-${tradeRef}`}>{tradeRef}</button>
}

export function BookBadge({ book }: { book: string }) {
  if (book === 'DRY') return <span className="badge amber" title="Simulated by SimBroker — DRY book">🧪 DRY</span>
  return null
}

export function ChartEye({ contract }: { contract: string | null }) {
  const set = useUi((s) => s.set)
  if (!contract) return null
  return <button type="button" className="btn sm icon" style={{ width: 22, height: 22, marginLeft: 4, border: 'none', background: 'transparent', color: 'var(--text-dim)' }} onClick={(e) => { e.stopPropagation(); set({ chartContract: contract }) }} title="Option chart" aria-label={`Open chart for ${contract}`}><ChartCandlestick size={14} /></button>
}

// ── working orders ──────────────────────────────────────────────────────────
export function OrdersTable({ orders, showTarget }: { orders: OrderView[]; showTarget?: boolean }) {
  const [modify, setModify] = useState<OrderView | null>(null)
  if (!orders.length) return <div className="empty" data-testid="orders-empty">No working orders</div>
  return (
    <>
      <div className="scroll" style={{ maxHeight: 260 }}>
        <table className="tbl" data-testid="orders-table">
          <thead><tr><th>Trade#</th><th>Contract</th><th>Action</th><th className="r">Qty</th><th className="r">Entry</th><th className="r">Limit</th>{showTarget && <th>Role</th>}<th className="r">Bid</th><th className="r">Ask</th><th>Status</th><th>Brk</th><th /></tr></thead>
          <tbody>
            {orders.map((o) => (
              <tr key={o.orderId} className={o.side === 'BUY' ? 'buy' : 'sell'} data-testid={`order-${o.orderId}`}>
                <td><TradeRef id={o.tradeId} tradeRef={o.tradeRef} /> <BookBadge book={o.book} /></td>
                <td className="gold">{o.label} <ChartEye contract={o.contract} /></td>
                <td className={o.side === 'BUY' ? 'green' : 'red'}>{o.side} {o.type}</td>
                <td className="r">{o.filledQty ? `x${o.qty - o.filledQty} (${o.filledQty}/${o.qty})` : o.qty}</td>
                <td className="r">{px(o.entryPx)}</td>
                <td className="r">{o.type === 'MKT' ? 'MKT' : px(o.limitPx)}</td>
                {showTarget && <td><span className="badge dim">{o.role}</span></td>}
                <td className="r">{px(o.bid)}</td><td className="r">{px(o.ask)}</td>
                <td><StatusBadge tone={o.state === 'PARTIAL' ? 'amber' : o.state === 'UNKNOWN' ? 'red' : o.state.endsWith('PENDING') ? 'cyan' : 'green'}>{o.state}</StatusBadge></td>
                <td className="dim">{VENUE_LABEL[o.venue]}</td>
                <td className="row" style={{ gap: 3 }}>
                  <Btn size="sm" tone="blue" onClick={() => setModify(o)} disabled={o.type === 'MKT' || o.state.endsWith('PENDING')} testId={`modify-${o.orderId}`}>Modify</Btn>
                  <Btn size="sm" tone="red" onClick={() => run('cancel_order', { order_id: o.orderId }, `Cancel sent · ${o.label}`)} disabled={o.state === 'CANCEL_PENDING'} testId={`cancel-${o.orderId}`}>✕</Btn>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {modify && <ModifyDialog order={modify} onClose={() => setModify(null)} />}
    </>
  )
}

export function ModifyDialog({ order, onClose }: { order: OrderView; onClose: () => void }) {
  const live = (useOrders() ?? []).find((o) => o.orderId === order.orderId) ?? order
  const [price, setPrice] = useState(live.limitPx ?? '')
  const [qty, setQty] = useState(live.qty)
  const changed = price !== live.limitPx || qty !== live.qty
  const step = (d: number) => setPrice((p) => Math.max(0.05, Number(p || 0) + d).toFixed(2))
  return (
    <Modal title={`Modify ${live.side} · ${live.label}`} onClose={onClose} testId="modify-dialog">
      <div className="kv" style={{ marginBottom: 10 }}>
        <span>Trade</span><span>{live.tradeRef}</span><span>Current limit</span><span>{px(live.limitPx)}</span>
        <span>Live bid / ask</span><span>{px(live.bid)} / {px(live.ask)}</span><span>Filled</span><span>{live.filledQty}/{live.qty}</span>
      </div>
      <div className="row" style={{ marginBottom: 8 }}>
        <span className="label">Fill</span>
        <Btn size="sm" onClick={() => live.bid && setPrice(live.bid)}>Bid</Btn>
        <Btn size="sm" onClick={() => live.bid && live.ask && setPrice(((Number(live.bid) + Number(live.ask)) / 2).toFixed(2))}>Mid</Btn>
        <Btn size="sm" onClick={() => live.ask && setPrice(live.ask)}>Ask</Btn>
      </div>
      <div className="row" style={{ marginBottom: 8 }}>
        <span className="label" style={{ width: 40 }}>Price</span>
        <Btn size="sm" onClick={() => step(-0.05)}>−</Btn>
        <input className="input" style={{ width: 90 }} value={price} onChange={(e) => setPrice(e.target.value)} aria-label="New limit price" data-testid="modify-price"
          onKeyDown={(e) => { if (e.key === 'ArrowUp') step(0.05); if (e.key === 'ArrowDown') step(-0.05) }} />
        <Btn size="sm" onClick={() => step(0.05)}>+</Btn>
        <span className="dim">snaps to the instrument tick grid</span>
      </div>
      <div className="row" style={{ marginBottom: 14 }}>
        <span className="label" style={{ width: 40 }}>Qty</span>
        <Btn size="sm" onClick={() => setQty((q) => Math.max(live.filledQty + 1, q - 1))}>−</Btn>
        <input className="input" style={{ width: 60 }} value={qty} onChange={(e) => setQty(Math.max(1, Math.floor(Number(e.target.value) || 1)))} aria-label="New quantity" />
        <Btn size="sm" onClick={() => setQty((q) => q + 1)}>+</Btn>
      </div>
      <div className="row" style={{ justifyContent: 'flex-end' }}>
        <Btn onClick={onClose}>Cancel</Btn>
        <Btn tone="gold" disabled={!changed} testId="modify-submit" onClick={async () => { const r = await run('modify_order', { order_id: live.orderId, limit: price, qty }, `Modify sent · ${live.label} @ ${price}`); if (r.ok) onClose() }}>Submit change</Btn>
      </div>
    </Modal>
  )
}

// ── positions ───────────────────────────────────────────────────────────────
export function PositionBadges({ p }: { p: PositionView }) {
  const b: ReactNode[] = []
  const pr = p.protection
  if (p.reconciling) b.push(<StatusBadge key="rec" tone="amber"><RefreshCw size={11} /> reconciling</StatusBadge>)
  if (p.entryWorking) b.push(<StatusBadge key="buy" tone="cyan">buy filling</StatusBadge>)
  if (pr.state === 'EXIT_MODE') b.push(<StatusBadge key="cl" tone="red">CLOSING{p.shield?.ladderRung ? ` · ${p.shield.ladderRung}` : ''}</StatusBadge>)
  if (p.shield?.profitLocked) b.push(<StatusBadge key="lock" tone="green"><Lock size={11} /> profit locked</StatusBadge>)
  if (pr.state === 'COVERED') b.push(<StatusBadge key="cov" tone="green" title={`Protective sell ${pr.working}/${pr.required}`}><ShieldCheck size={11} /> covered</StatusBadge>)
  else if (pr.state === 'GAP' || (pr.working > 0 && pr.working < pr.required)) b.push(<StatusBadge key="gap" tone="amber"><ShieldHalf size={11} /> {pr.working}/{pr.required} covered</StatusBadge>)
  else if (pr.state === 'OVER') b.push(<StatusBadge key="over" tone="red"><ShieldAlert size={11} /> over {pr.working}/{pr.required}</StatusBadge>)
  else if (pr.state !== 'EXIT_MODE' && pr.working === 0) b.push(<StatusBadge key="none" tone="red" title={p.policy === 'USER_MANAGED' ? 'User managed — Intellect will not place a sell' : 'The system will place protection'}><ShieldOff size={11} /> no sell{p.policy === 'USER_MANAGED' ? '' : ' · placing'}</StatusBadge>)
  if (p.policy === 'USER_MANAGED') b.push(<StatusBadge key="man" tone="purple"><User size={11} /> user managed</StatusBadge>)
  if (p.policy === 'PROTECTION_ONLY') b.push(<StatusBadge key="po" tone="cyan">protection only</StatusBadge>)
  if (p.policy === 'UNRESOLVED') b.push(<StatusBadge key="un" tone="amber">UNRESOLVED</StatusBadge>)
  if (p.shield) b.push(<StatusBadge key="sh" tone="gold" title={`Hard stop ${p.shield.hardStopPx}`}><Shield size={11} /> {p.shield.name === 'DAY' ? 'Day' : 'Rapid'} · {p.shield.nextRule}{p.shield.etaS !== null ? ` in ${hms(p.shield.etaS)}` : ''}</StatusBadge>)
  return <span className="row wrap" style={{ gap: 3 }}>{b}</span>
}

export function PositionsTable({ positions, compact, orders }: { positions: PositionView[]; compact?: boolean; orders?: OrderView[] }) {
  const [exit, setExit] = useState<PositionView | null>(null)
  const [modify, setModify] = useState<OrderView | null>(null)
  const [mkt, setMkt] = useState<PositionView | null>(null)
  if (!positions.length) return <div className="empty" data-testid="positions-empty">No open positions — Manual or a strategy lane will open one</div>
  return (
    <>
      <div className="scroll" style={{ maxHeight: compact ? 260 : 420 }}>
        <table className="tbl" data-testid="positions-table">
          <thead><tr><th>Trade#</th><th>Contract</th><th className="r">Qty</th><th className="r">Entry</th><th className="r">Limit</th><th className="r">Δ Tgt</th><th className="r">Bid</th><th className="r">Ask</th><th className="r">P/L %</th><th className="r">P/L $</th><th>Brk</th>{!compact && <th>Status</th>}<th /></tr></thead>
          <tbody>
            {positions.map((p) => {
              const tgt = p.protection.targetPx
              const tgtPct = tgt ? ((Number(tgt) - Number(p.avgCost)) / Number(p.avgCost)) * 100 : null
              const progress = tgt ? (Number(p.bid) - Number(p.avgCost)) / (Number(tgt) - Number(p.avgCost) || 1) : 0
              const nested = (orders ?? []).filter((o) => o.tradeId === p.tradeId)
              return (
                <Fragment key={`${p.exposureKey}|${p.tradeId}`}>
                <tr className={p.reconciling ? 'warnrow' : 'buy'} data-testid={`position-${p.tradeRef}`}>
                  <td><TradeRef id={p.tradeId} tradeRef={p.tradeRef} /> <BookBadge book={p.book} /></td>
                  <td className="gold">{p.label} <ChartEye contract={p.contract} /><div style={{ width: 90, marginTop: 2 }}><Bar value={Math.max(0, progress)} max={1} color={progress >= 0 ? 'var(--green)' : 'var(--red)'} /></div></td>
                  <td className="r">{p.qty}</td>
                  <td className="r">{px(p.avgCost)}</td>
                  <td className="r">{px(tgt)}</td>
                  <td className="r dim">{pct(tgtPct, 0)}</td>
                  <td className="r">{px(p.bid)}</td><td className="r">{px(p.ask)}</td>
                  <td className="r" style={{ color: signColor(p.pnlPct) }}>{pct(p.pnlPct)}</td>
                  <td className="r" style={{ color: signColor(p.pnl), fontWeight: 700 }}>{money(p.pnl, { sign: true })}</td>
                  <td className="dim">{VENUE_LABEL[p.venue]}</td>
                  {!compact && <td style={{ whiteSpace: 'normal', maxWidth: 360 }}><PositionBadges p={p} /></td>}
                  <td className="row" style={{ gap: 3 }}>
                    <Btn size="sm" tone="blue" onClick={() => setExit(p)} disabled={p.protection.state === 'EXIT_MODE'} title={p.protection.state === 'EXIT_MODE' ? 'Exit already in progress' : 'Limit exit'} testId={`limit-exit-${p.tradeRef}`}>Limit</Btn>
                    <Btn size="sm" tone="red" onClick={() => setMkt(p)} disabled={p.protection.state === 'EXIT_MODE'} testId={`market-exit-${p.tradeRef}`}>Market</Btn>
                    {!compact && <PolicyMenu p={p} />}
                  </td>
                </tr>
                {nested.map((o) => (
                  <tr key={o.orderId} className="sell" data-testid={`nested-order-${o.orderId}`}>
                    <td className="dim" style={{ paddingLeft: 18 }}>└ {o.role}</td>
                    <td colSpan={compact ? 10 : 11} className="dim">{o.side} {o.type} {o.filledQty ? `x${o.qty - o.filledQty} (${o.filledQty}/${o.qty})` : o.qty} @ {o.type === 'MKT' ? 'MKT' : px(o.limitPx)} · <StatusBadge tone={o.state === 'PARTIAL' ? 'amber' : o.state === 'UNKNOWN' ? 'red' : 'green'}>{o.state}</StatusBadge></td>
                    <td className="row" style={{ gap: 3 }}>
                      <Btn size="sm" tone="blue" onClick={() => setModify(o)} disabled={o.type === 'MKT' || o.state.endsWith('PENDING')}>Modify</Btn>
                      <Btn size="sm" tone="red" onClick={() => run('cancel_order', { order_id: o.orderId }, `Cancel sent · ${o.label}`)} disabled={o.state === 'CANCEL_PENDING'}>✕</Btn>
                    </td>
                  </tr>
                ))}
                </Fragment>
              )
            })}
          </tbody>
        </table>
      </div>
      {exit && <LimitExitDialog pos={exit} onClose={() => setExit(null)} />}
      {modify && <ModifyDialog order={modify} onClose={() => setModify(null)} />}
      {mkt && <ConfirmBox title={`Market exit · ${mkt.label}`} okText="Exit now" onCancel={() => setMkt(null)}
        onOk={async () => { await run('flatten', { exposure_key: mkt.exposureKey }, `Exit ladder started · ${mkt.label}`); setMkt(null) }}
        text={`Sells ${mkt.qty} through the marketable-limit ladder (bid − 2 ticks, re-priced every second ×3, then MKT). Any working protective sell is replaced, never stacked.`} />}
    </>
  )
}

export function LimitExitDialog({ pos, onClose }: { pos: PositionView; onClose: () => void }) {
  const [price, setPrice] = useState(pos.protection.targetPx ?? pos.ask)
  return (
    <Modal title={`Limit exit · ${pos.label}`} onClose={onClose} testId="limit-exit-dialog">
      <div className="kv" style={{ marginBottom: 10 }}>
        <span>Qty</span><span>{pos.qty}</span><span>Entry</span><span>{px(pos.avgCost)}</span><span>Bid / Ask</span><span>{px(pos.bid)} / {px(pos.ask)}</span>
        <span>Working sell</span><span>{pos.protection.working ? `${pos.protection.working} @ ${px(pos.protection.targetPx)}` : 'none'}</span>
      </div>
      <div className="row" style={{ marginBottom: 8 }}>
        <span className="label">Fill</span>
        <Btn size="sm" onClick={() => setPrice(pos.bid)}>Bid</Btn>
        <Btn size="sm" onClick={() => setPrice(((Number(pos.bid) + Number(pos.ask)) / 2).toFixed(2))}>Mid</Btn>
        <Btn size="sm" onClick={() => setPrice(pos.ask)}>Ask</Btn>
        <input className="input" style={{ width: 90 }} value={price} onChange={(e) => setPrice(e.target.value)} aria-label="Exit limit price" data-testid="limit-exit-price" />
      </div>
      <div className="dim" style={{ marginBottom: 12 }}>{pos.protection.working ? 'Modifies the existing protective sell — one sell per position, never two.' : 'Places one protective sell for the full quantity.'}</div>
      <div className="row" style={{ justifyContent: 'flex-end' }}>
        <Btn onClick={onClose}>Cancel</Btn>
        <Btn tone="gold" testId="limit-exit-submit" onClick={async () => { const r = await run('limit_exit', { exposure_key: pos.exposureKey, limit: price }, `Limit exit @ ${price} · ${pos.label}`); if (r.ok) onClose() }}>Submit</Btn>
      </div>
    </Modal>
  )
}

const POLICIES: { v: Policy; label: string; note: string }[] = [
  { v: 'SYSTEM_MANAGED', label: 'System managed', note: 'Target, shield and stops run automatically' },
  { v: 'PROTECTION_ONLY', label: 'Protection only', note: 'Shield and target only, no other automation' },
  { v: 'USER_MANAGED', label: 'User managed', note: 'Intellect never acts without your command' },
]
export function PolicyMenu({ p }: { p: PositionView }) {
  const [open, setOpen] = useState(false)
  return (
    <span style={{ position: 'relative' }}>
      <Btn size="sm" onClick={() => setOpen((o) => !o)} title="Management policy" testId={`policy-${p.tradeRef}`}>⋯</Btn>
      {open && (
        <div className="card" style={{ position: 'absolute', right: 0, top: 22, zIndex: 50, width: 250, padding: 6 }} role="menu">
          {POLICIES.map((o) => (
            <button key={o.v} type="button" role="menuitem" className="btn" style={{ width: '100%', justifyContent: 'flex-start', marginBottom: 3, whiteSpace: 'normal', textAlign: 'left' }} aria-pressed={p.policy === o.v}
              onClick={async () => { setOpen(false); await run('set_policy', { exposure_key: p.exposureKey, policy: o.v }, `Policy → ${o.label} · ${p.label}`) }}>
              <span style={{ color: p.policy === o.v ? 'var(--gold)' : undefined }}>{p.policy === o.v ? '● ' : ''}{o.label}<br /><span className="dim" style={{ fontWeight: 400 }}>{o.note}</span></span>
            </button>
          ))}
        </div>
      )}
    </span>
  )
}

/** Spread rows with leg drawer and close (Positions; Manual MULTI). */
export function SpreadsTable({ spreads, extra }: { spreads: SpreadView[]; extra?: { head: string; cell: (s: SpreadView) => ReactNode } }) {
  const [legs, setLegs] = useState<string | null>(null)
  const [close, setClose] = useState<SpreadView | null>(null)
  if (!spreads.length) return <div className="empty">No open spreads — use the Ticket tab</div>
  const sel = spreads.find((s) => s.tradeId === legs)
  return (
    <>
      <table className="tbl" data-testid="spreads-table">
        <thead><tr><th>Trade#</th><th>Structure</th><th>Legs</th><th className="r">Qty</th><th className="r">Entry</th><th className="r">Now</th><th className="r">P&L</th><th className="r">% max</th><th className="r">Max loss</th>{extra && <th className="r">{extra.head}</th>}<th>Exits</th><th>State</th><th /></tr></thead>
        <tbody>{spreads.map((s) => (
          <tr key={s.tradeId} data-testid={`spread-${s.tradeRef}`}>
            <td><TradeRef id={s.tradeId} tradeRef={s.tradeRef} /> <BookBadge book={s.book} /></td>
            <td className="gold">{s.structure.replace(/_/g, ' ')}</td>
            <td className="dim">{s.label}</td>
            <td className="r">{s.qty}</td>
            <td className="r">{px(s.netEntry)} {s.credit ? 'CR' : 'DB'}</td>
            <td className="r">{px(s.netNow)}</td>
            <td className="r" style={{ color: signColor(s.pnl), fontWeight: 700 }}>{money(s.pnl, { sign: true })}</td>
            <td className="r"><Ring pct={s.pctOfMax} /></td>
            <td className="r red">{money(s.maxLoss)}</td>
            {extra && <td className="r">{extra.cell(s)}</td>}
            <td className="dim">TP {s.exits.takeProfitPct.toFixed(0)}% · SL {s.exits.stopLossPct.toFixed(0)}% · EOD {s.exits.eod}</td>
            <td><StatusBadge tone={s.state === 'OPEN' ? 'green' : 'amber'}>{s.working ? `${s.state} · ${s.working.role === 'EXIT' ? 'closing' : 'entry working'} @ ${s.working.net}` : s.state}</StatusBadge></td>
            <td className="row" style={{ gap: 3 }}>
              <Btn size="sm" onClick={() => setLegs(s.tradeId)} testId={`legs-${s.tradeRef}`}>▸ legs</Btn>
              <Btn size="sm" tone="red" disabled={s.state !== 'OPEN'} onClick={() => setClose(s)} testId={`close-spread-${s.tradeRef}`}>Close</Btn>
            </td>
          </tr>
        ))}</tbody>
      </table>
      {sel && (
        <Modal title={`${sel.structure.replace(/_/g, ' ')} · ${sel.tradeRef}`} onClose={() => setLegs(null)} testId="spread-legs" width={640}>
          <table className="tbl"><thead><tr><th>Leg</th><th>Side</th><th className="r">Qty</th><th className="r">Fill</th><th className="r">Bid</th><th className="r">Ask</th><th className="r">P&L</th></tr></thead>
            <tbody>{sel.legs.map((l) => <tr key={l.contract} className={l.side === 'BUY' ? 'buy' : 'sell'}><td className="gold">{l.contract}</td><td className={l.side === 'BUY' ? 'green' : 'red'}>{l.side}</td><td className="r">{l.qty}</td><td className="r">{px(l.fillPx)}</td><td className="r">{px(l.bid)}</td><td className="r">{px(l.ask)}</td><td className="r" style={{ color: signColor(l.pnl) }}>{money(l.pnl, { sign: true })}</td></tr>)}</tbody></table>
          <StrikeRange legs={sel.legs} />
          <div className="dim" style={{ marginTop: 8 }}>Legs move together as one native combo. Intellect never legs in or out of a spread. Width {px(sel.width)}; a close price outside 0…width is refused (INVALID_SPREAD_CLOSE_PRICE).</div>
        </Modal>
      )}
      {close && <ConfirmBox title={`Close ${close.structure.replace(/_/g, ' ')} · ${close.tradeRef}`} okText="Close combo" onCancel={() => setClose(null)}
        onOk={async () => { await run('close_spread', { trade_id: close.tradeId }, `Close combo sent · ${close.tradeRef}`); setClose(null) }}
        text={`Closes all ${close.legs.length} legs as one combo at about ${px(close.netNow)} (${close.credit ? 'debit to close' : 'credit to close'}). P&L now ${money(close.pnl, { sign: true })}.`} />}
    </>
  )
}

export function Ring({ pct: p, size = 26 }: { pct: number; size?: number }) {
  const r = size / 2 - 3, c = 2 * Math.PI * r, v = Math.max(-100, Math.min(100, p))
  return (
    <span className="row" style={{ gap: 4, justifyContent: 'flex-end' }}>
      <svg width={size} height={size} aria-hidden="true"><circle cx={size / 2} cy={size / 2} r={r} fill="none" stroke="#1e293b" strokeWidth="3" />
        <circle cx={size / 2} cy={size / 2} r={r} fill="none" stroke={v >= 0 ? 'var(--green)' : 'var(--red)'} strokeWidth="3" strokeDasharray={`${(Math.abs(v) / 100) * c} ${c}`} transform={`rotate(-90 ${size / 2} ${size / 2})`} /></svg>
      {p.toFixed(0)}%
    </span>
  )
}

function StrikeRange({ legs }: { legs: SpreadView['legs'] }) {
  const ks = legs.map((l) => Number(l.contract.split(':')[2]))
  const lo = Math.min(...ks), hi = Math.max(...ks), span = hi - lo || 1
  return (
    <div style={{ position: 'relative', height: 34, margin: '14px 10px 0', borderTop: '1px solid var(--border-strong)' }} aria-label="Strike range diagram">
      {legs.map((l, i) => { const k = ks[i]!; return (
        <div key={l.contract} style={{ position: 'absolute', left: `${((k - lo) / span) * 100}%`, top: -5, transform: 'translateX(-50%)', textAlign: 'center' }}>
          <div style={{ width: 9, height: 9, borderRadius: 2, background: l.side === 'SELL' ? 'var(--red)' : 'var(--green)', margin: '0 auto' }} />
          <div className="mono dim" style={{ fontSize: 9, marginTop: 3 }}>{k}{l.contract.endsWith('C') ? 'C' : 'P'}</div>
        </div>) })}
    </div>
  )
}
