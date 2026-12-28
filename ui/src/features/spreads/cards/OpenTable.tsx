import { Fragment, useState } from 'react'
import type { OpenSpread } from '@/data/spreads'
import { formatHold } from '@/shared/duration'
import { PnlPill } from '@/shared/PnlPill'
import { TradeLink } from '@/shared/TradeLink'
import { isPaused, nearestCushion } from '../logic/book'
import { money, percent, signed } from '../logic/format'
import table from '../records/Table.module.css'
import { Bias } from './Bias'
import { LegChips } from './LegChips'
import { MiniTrack } from './MiniTrack'
import { OpenDetail, type RowActions } from './OpenDetail'
import styles from './OpenTable.module.css'
const COLUMNS = ['#', 'Spread', 'Legs · bid / ask', 'Qty', 'Entry', 'Now', 'P/L', '% of max', 'Cushion', 'Max profit', 'Max loss', 'Held', 'Exit rules', ''] as const
const NUMERIC = new Set<string>(['Qty', 'Entry', 'Now', 'P/L', '% of max', 'Cushion', 'Max profit', 'Max loss'])
const cushionTitle = (n: ReturnType<typeof nearestCushion>): string | undefined => (n === null ? undefined : `${n.pts < 0 ? 'Nearest short strike is breached' : 'Distance to the nearest short strike'}${n.em === null ? '' : `: ${Math.abs(n.em).toFixed(1)} expected moves`}`)
interface RowProps { readonly s: OpenSpread; readonly open: boolean; readonly onToggle: () => void; readonly onCloseNow: (s: OpenSpread) => void; readonly busy: boolean }
/** The way to the exits, or why no exit rule works now. */
function Rules({ s }: { s: OpenSpread }) {
  if (s.exits.armed) return <MiniTrack s={s} />
  if (isPaused(s)) return <span title={s.book === 'DRY' ? 'A dry run: its exit rules send no order' : 'It is closing: its exit rules wait'}>paused</span>
  return <span className={styles.noExit} title="No exit rule is armed for this spread">NO EXIT</span>
}
function Row({ s, open, onToggle, onCloseNow, busy }: RowProps) {
  const near = nearestCushion(s.legs)
  return (
    <tr className={styles.row} data-open={open}>
      <td><TradeLink id={s.trade_id} />{s.book === 'DRY' ? <span className={table.tag} title="Dry run: not sent to a broker">🧪 DRY</span> : null}</td>
      <td><span className={styles.what}><span className={table.sym}>{s.symbol}</span><Bias bias={s.bias} /></span><span className={styles.struct}>{s.structure_label}</span></td>
      <td><LegChips legs={s.legs} /></td>
      <td data-num="true">{s.qty}</td>
      <td data-num="true" title={s.credit ? 'credit' : 'debit'}>{money(s.entry_net, s.currency)}<span className={styles.kind}>{s.credit ? 'cr' : 'db'}</span></td>
      <td data-num="true">{money(s.current_net, s.currency)}</td>
      <td data-num="true"><PnlPill pnl={s.pnl} text={signed(s.pnl, s.currency)} /></td>
      <td data-num="true">{percent(s.pct_of_max, { sign: true })}</td>
      <td data-num="true" className={near !== null && near.pts < 0 ? styles.breach : undefined} title={cushionTitle(near)}>{near === null ? '—' : `${near.pts.toFixed(1)} pts`}</td>
      <td data-num="true" className={styles.gain}>{s.max_profit === null ? 'not capped' : money(s.max_profit, s.currency)}</td>
      <td data-num="true" className={styles.loss}>{money(s.max_loss, s.currency)}</td>
      <td className={styles.held}>{formatHold(s.held_s)}</td>
      <td><Rules s={s} /></td>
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
 * Open spreads, one flat line each as in V1 (entry, now, P/L, cushion, most it can make and lose, how long, exit rules), with every leg's live bid and ask on the line. A lone spread opens by itself;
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
