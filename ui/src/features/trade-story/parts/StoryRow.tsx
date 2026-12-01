import type { TradeRow } from '@/data/trades'
import { pnlTone } from '@/shared/tone'
import { formatPercent, returnPct } from '../logic/format'
import { groupOf } from '../logic/stages'
import type { MoneyFormat } from '../useMoney'
import { DirectionChip } from '@/shared/DirectionChip'
import { PnlPill } from '@/shared/PnlPill'
import { StageChip } from './StageChip'
import { TradeRef } from '@/shared/TradeRef'
import styles from './StoryRow.module.css'
interface StoryRowProps { readonly trade: TradeRow; readonly money: MoneyFormat; readonly onOpen: (id: string) => void }
/** One trade in the Story list. Completed trades show their result; the others show their stage. */
export function StoryRow({ trade, money, onOpen }: StoryRowProps) {
  const done = groupOf(trade) === 'completed'
  const ret = returnPct(trade)
  const symbol = trade.underlying_symbol
  return (
    <button type="button" className={styles.row} data-tone={done ? pnlTone(trade.realized_pnl) : 'none'} onClick={() => { onOpen(trade.trade_id) }}>
      <span className={styles.bar} aria-hidden="true" />
      <span className={styles.who}>
        <TradeRef id={trade.trade_id} />
        <DirectionChip direction={trade.direction} words="option" />
        <span className={styles.symbol}>{symbol}</span>
        <span className={styles.strategy}>{trade.strategy_name ?? '—'}</span>
      </span>
      <span className={styles.num}>{money(trade.entry_price, symbol)}</span>
      <span className={styles.num}>{done ? money(trade.exit_price, symbol) : '—'}</span>
      <span className={styles.ret} data-tone={ret === null ? 'none' : ret >= 0 ? 'good' : 'bad'}>{done ? formatPercent(ret) : '—'}</span>
      <span className={styles.result}>
        {done ? <PnlPill pnl={trade.realized_pnl} text={money(trade.realized_pnl, symbol, { sign: true })} /> : <StageChip stage={trade.current_stage} />}
      </span>
    </button>
  )
}
