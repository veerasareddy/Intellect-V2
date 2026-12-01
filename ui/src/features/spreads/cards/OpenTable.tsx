import { Fragment, useState } from 'react'
import type { OpenSpread } from '@/data/spreads'
import { formatHold } from '@/shared/duration'
import { PnlPill } from '@/shared/PnlPill'
import { TradeLink } from '@/shared/TradeLink'
import { money, netText, percent, signed } from '../logic/format'
import table from '../records/Table.module.css'
import { Bias } from './Bias'
import { LegChips } from './LegChips'
import { MiniTrack } from './MiniTrack'
import { OpenDetail, type RowActions } from './OpenDetail'
import styles from './OpenTable.module.css'
const COLUMNS = ['#', 'Spread', 'Entry', 'Now', 'P/L', 'Stop ◂ now ▸ target', ''] as const
const NUMERIC = new Set<string>(['Entry', 'Now', 'P/L'])
interface RowProps { readonly s: OpenSpread; readonly open: boolean; readonly onToggle: () => void; readonly onCloseNow: (s: OpenSpread) => void; readonly busy: boolean }
function Row({ s, open, onToggle, onCloseNow, busy }: RowProps) {
  return (
    <tr className={styles.row} data-open={open}>
      <td><TradeLink id={s.trade_id} />{s.book === 'DRY' ? <span className={table.tag} title="Dry run: not sent to a broker">🧪 DRY</span> : null}<span className={styles.held}>{s.state_text} · {formatHold(s.held_s)}</span></td>
      <td><span className={styles.what}><span className={table.sym}>{s.symbol}</span><Bias bias={s.bias} /><strong>{s.structure_label} ×{s.qty}</strong></span><LegChips legs={s.legs} /></td>
      <td data-num="true">{netText(s.entry_net, s.credit, s.currency)}</td>
      <td data-num="true">{money(s.current_net, s.currency)}</td>
      <td data-num="true"><PnlPill pnl={s.pnl} text={signed(s.pnl, s.currency)} /><span className={styles.pct}>{percent(s.pct_of_max, { sign: true })} of max</span></td>
      <td><MiniTrack s={s} /></td>
      <td>
        <span className={table.actions}>
          <button type="button" className={styles.manage} aria-expanded={open} aria-label={`${open ? 'Hide' : 'Manage'} ${s.trade_id}`} onClick={onToggle}>{open ? 'Hide ▴' : 'Manage ▾'}</button>
          <button type="button" className={table.close} disabled={s.state !== 'OPEN' || busy} aria-label={`Close ${s.trade_id} now`} onClick={() => { onCloseNow(s) }}>Close</button>
        </span>
      </td>
    </tr>
  )
}
/**
 * Open spreads, one line each, so five or ten fit on the screen, with every leg's live bid and ask on the line. A lone spread opens by itself;
 * Manage opens any other under its line (one at a time): the exit rules to edit, and the ways to close.
 */
export function OpenTable({ rows, actions }: { rows: readonly OpenSpread[]; actions: RowActions }) {
  const [chosen, setChosen] = useState<string | null | undefined>(undefined)
  const openId = chosen === undefined ? (rows.length === 1 ? (rows[0]?.trade_id ?? null) : null) : chosen
  if (rows.length === 0) return <p className={table.empty}>No open spreads. Place one with the ticket, and it appears here as soon as the broker fills it.</p>
  return (
    <div className={table.wrap}>
      <table className={table.table} aria-label="Open spreads">
        <thead><tr>{COLUMNS.map((c, i) => <th key={`${c}${String(i)}`} scope="col" data-num={NUMERIC.has(c)}>{c}</th>)}</tr></thead>
        <tbody>
          {rows.map((s) => (
            <Fragment key={s.trade_id}>
              <Row s={s} open={openId === s.trade_id} busy={actions.busy} onToggle={() => { setChosen(openId === s.trade_id ? null : s.trade_id) }} onCloseNow={actions.closeNow} />
              {openId === s.trade_id ? <tr className={table.detail}><td colSpan={COLUMNS.length}><OpenDetail s={s} actions={actions} /></td></tr> : null}
            </Fragment>
          ))}
        </tbody>
      </table>
    </div>
  )
}
