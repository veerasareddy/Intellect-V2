import type { PositionRow } from '@/data/positions'
import { useCommandLock } from '@/shared/locks'
import { formatMoney } from '@/shared/money'
import { Panel } from '@/shared/Panel'
import { PnlPill } from '@/shared/PnlPill'
import { protectionBadge } from '@/shared/protection'
import { TradeLink } from '@/shared/TradeLink'
import type { StripAction } from '../logic/stripText'
import styles from './Strip.module.css'
const QUICK = [10, 25] as const
interface PositionsProps { readonly symbol: string; readonly rows: readonly PositionRow[]; readonly selected: string | null; readonly busy: boolean; readonly onSelect: (tradeId: string) => void; readonly onAsk: (a: StripAction) => void }
/** The open positions of the instrument on screen, at the bid. Click a row to select it: X exits the selected one (after asking). */
export function PositionsStrip({ symbol, rows, selected, busy, onSelect, onAsk }: PositionsProps) {
  const lock = useCommandLock()
  return (
    <Panel title={`Positions · ${symbol} (${String(rows.length)})`} headerRight={rows.length > 0 ? <span className={styles.hint}>X exits the highlighted row</span> : null}>
      {rows.length === 0 ? <p className={styles.empty}>No open positions on {symbol}.</p> : (
        <div className={styles.scroll}>
          <table className={styles.table} aria-label={`Open positions on ${symbol}`}>
            <thead><tr><th>Trade</th><th>Contract</th><th>Qty</th><th>Entry</th><th>Bid</th><th>P&amp;L</th><th>Protection</th><th><span className={styles.sr}>Actions</span></th></tr></thead>
            <tbody>
              {rows.map((p) => {
                const badge = protectionBadge(p)
                return (
                  <tr key={p.allocation_id} data-selected={p.trade_id === selected} aria-selected={p.trade_id === selected} onClick={() => { onSelect(p.trade_id) }}>
                    <td><TradeLink id={p.trade_id} /></td><td>{p.contract}</td><td>{p.qty}</td><td>{formatMoney(p.avg_cost, p.currency, { decimals: 4 })}</td><td>{formatMoney(p.bid, p.currency)}</td>
                    <td><PnlPill pnl={p.pnl} text={formatMoney(p.pnl, p.currency, { sign: true })} /></td>
                    <td><span className={styles.status} data-tone={badge.tone} title={badge.detail}>{badge.text}</span></td>
                    <td className={styles.actions}>
                      {QUICK.map((pct) => <button key={pct} type="button" {...lock(busy, `Limit sell ${String(pct)}% above what it cost`)} aria-label={`Sell ${p.trade_id} at ${String(pct)} percent above entry`} onClick={(e) => { e.stopPropagation(); onAsk({ kind: 'sell-above', row: p, pct }) }}>+{pct}%</button>)}
                      <button type="button" {...lock(busy)} aria-label={`Exit ${p.trade_id} at market`} onClick={(e) => { e.stopPropagation(); onAsk({ kind: 'exit', row: p }) }}>Exit</button>
                      <button type="button" {...lock(busy)} aria-label={`Limit exit for ${p.trade_id}`} onClick={(e) => { e.stopPropagation(); onAsk({ kind: 'limit', row: p }) }}>Limit</button>
                    </td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        </div>
      )}
    </Panel>
  )
}
