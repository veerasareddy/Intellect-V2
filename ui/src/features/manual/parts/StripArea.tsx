import { CommandBanner } from '@/shared/CommandBanner'
import { listed } from '@/shared/positions/orders'
import { ActionDialogs } from '@/shared/positions/ActionDialogs'
import type { Actions } from '@/shared/positions/useActions'
import type { Book } from '../useBook'
import { OrdersStrip } from './OrdersStrip'
import { PositionsStrip } from './PositionsStrip'
import styles from './StripArea.module.css'

interface AreaProps { readonly symbol: string; readonly book: Book; readonly actions: Actions; readonly selected: string | null; readonly onSelect: (tradeId: string) => void }

/** The working orders and positions of the instrument on screen, with the questions they ask before a command. */
export function StripArea({ symbol, book, actions, selected, onSelect }: AreaProps) {
  const mine = (row: { contract: { instrument: string } | null }): boolean => row.contract?.instrument === symbol
  const orders = book.orders === null ? null : listed(book.orders).filter(mine)
  const rows = book.data === null ? null : book.positions.filter(mine)
  return (
    <>
      {actions.banners.map((banner) => <CommandBanner key={banner.subject} banner={banner} onClose={() => { actions.clearBanner(banner.subject) }} />)}
      <div className={styles.strip}>
        <OrdersStrip symbol={symbol} orders={orders} pending={actions.pending} onAsk={actions.ask} />
        <PositionsStrip symbol={symbol} rows={rows} old={book.old} selected={selected} pending={actions.pending} onSelect={onSelect} onAsk={actions.ask} />
      </div>
      <ActionDialogs actions={actions} seen={book.seen} />
    </>
  )
}
