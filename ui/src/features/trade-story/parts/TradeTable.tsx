import type { TradeRow } from '@/data/trades'
import { groupOf } from '../logic/stages'
import { pnlTone } from '@/shared/tone'
import type { MoneyFormat } from '../useMoney'
import { DirectionChip } from '@/shared/DirectionChip'
import { PnlPill } from '@/shared/PnlPill'
import { StageChip } from './StageChip'
import { TradeRef } from '@/shared/TradeRef'
import styles from './TradeTable.module.css'
const COLUMNS = ['Trade #', 'Dir', 'Sym', 'Strategy', 'Scanner', 'Entry', 'Exit', 'P&L', 'Latency', 'Stage'] as const
const RIGHT = new Set<string>(['Entry', 'Exit', 'P&L', 'Latency'])
interface TradeTableProps { readonly trades: readonly TradeRow[]; readonly money: MoneyFormat; readonly onOpen: (id: string) => void }
export function TradeTable({ trades, money, onOpen }: TradeTableProps) {
  return (
    <table className={styles.table}>
      <thead><tr>{COLUMNS.map((c) => <th key={c} scope="col" data-right={RIGHT.has(c)}>{c}</th>)}</tr></thead>
      <tbody>
        {trades.map((t) => {
          const done = groupOf(t) === 'completed'
          const symbol = t.underlying_symbol
          return (
            <tr key={t.trade_id} className={styles.row} data-tone={done ? pnlTone(t.realized_pnl) : 'none'}>
              <td><button type="button" className={styles.open} onClick={() => { onOpen(t.trade_id) }}><TradeRef id={t.trade_id} /></button></td>
              <td><DirectionChip direction={t.direction} words="option" /></td>
              <td className={styles.symbol}>{symbol}</td>
              <td className={styles.text}>{t.strategy_name ?? '—'}</td>
              <td className={styles.muted}>{t.scanner_name ?? '—'}</td>
              <td className={styles.num}>{money(t.entry_price, symbol)}</td>
              <td className={styles.num}>{done ? money(t.exit_price, symbol) : '—'}</td>
              <td className={styles.num}>{done ? <PnlPill pnl={t.realized_pnl} text={money(t.realized_pnl, symbol, { sign: true })} /> : '—'}</td>
              <td className={styles.num}>{t.signal_to_fill_ms == null ? '—' : `${String(Math.round(t.signal_to_fill_ms))}ms`}</td>
              <td><StageChip stage={t.current_stage} /></td>
            </tr>
          )
        })}
      </tbody>
    </table>
  )
}
