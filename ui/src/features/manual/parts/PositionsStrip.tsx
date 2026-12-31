import type { Position } from '@/contract/types'
import { quoteCame } from '@/data/positionsEngine'
import { useCommandLock } from '@/shared/locks'
import { Panel } from '@/shared/Panel'
import type { Action } from '@/shared/positions/plan'
import { BOOK, contractName, money, price, protectionBadge, protectionPlace, quoteAge, toneOf } from '@/shared/positions/words'
import { TradeLink } from '@/shared/TradeLink'
import { useQuoteAge } from '@/shared/useQuoteAge'
import styles from './Strip.module.css'

const ABOVE = [['0.1', '10'], ['0.25', '25']] as const

interface PositionsProps {
  readonly symbol: string
  /** Null while what is held is not known. */
  readonly rows: readonly Position[] | null
  readonly old: boolean
  readonly selected: string | null
  readonly pending: (subject: string) => boolean
  readonly onSelect: (tradeId: string) => void
  readonly onAsk: (a: Action) => void
}
type RowProps = { p: Position } & Pick<PositionsProps, 'old' | 'selected' | 'pending' | 'onSelect' | 'onAsk'>

function Exits({ p, pending, onAsk }: Pick<RowProps, 'p' | 'pending' | 'onAsk'>) {
  const lock = useCommandLock()
  const busy = pending(p.trade_id)
  const short = p.side === 'SHORT' ? 'Intellect does not sell a short position.' : null
  const props = lock(busy || short !== null, short ?? undefined)
  const ask = (action: Action) => (e: { stopPropagation: () => void; detail: number }): void => { e.stopPropagation(); if (e.detail <= 1) onAsk(action) }
  return (
    <td className={styles.actions}>
      {ABOVE.map(([share, words]) => <button key={share} type="button" {...props} aria-label={`Sell ${p.trade_id} at ${words} percent above cost`} onClick={ask({ kind: 'sell-above', trade: p.trade_id, share, words: `${words}%` })}>+{words}%</button>)}
      <button type="button" {...props} aria-label={`Exit ${p.trade_id} at market`} onClick={ask({ kind: 'sell', trade: p.trade_id })}>Exit</button>
      <button type="button" {...props} aria-label={`Limit exit for ${p.trade_id}`} onClick={ask({ kind: 'limit', trade: p.trade_id })}>Limit</button>
    </td>
  )
}

function Row({ p, old, selected, pending, onSelect, onAsk }: RowProps) {
  const age = quoteAge(useQuoteAge(p.quote.age_ms, quoteCame(p.quote)))
  const badge = protectionBadge(p, old)
  return (
    <tr data-selected={p.trade_id === selected} aria-selected={p.trade_id === selected} onClick={() => { onSelect(p.trade_id) }}>
      <td><TradeLink id={p.trade_id} /></td>
      <td>{contractName(p)} <small>{BOOK[p.book]}</small></td>
      <td>{p.side === 'SHORT' ? 'SHORT ' : ''}{p.qty}</td>
      <td>{price(p.avg_cost)}</td>
      <td>{price(p.quote.bid)} <span className={styles.age} data-tone={old ? 'bad' : age.tone} title="Age of this quote">{old ? 'old' : age.text}</span></td>
      <td data-tone={old ? undefined : toneOf(p.pnl)}>{money(p.pnl, { sign: true })}</td>
      <td><span className={styles.status} data-tone={badge.tone} title={[badge.detail, protectionPlace(p)].filter(Boolean).join(' · ')}>{badge.text}</span></td>
      <Exits p={p} pending={pending} onAsk={onAsk} />
    </tr>
  )
}

/** The open positions of the instrument on screen, at the bid. Click a row to select it: X exits the selected one (after asking). */
export function PositionsStrip({ symbol, rows, ...each }: PositionsProps) {
  return (
    <Panel title={`Positions · ${symbol} (${rows === null ? '—' : String(rows.length)})`} headerRight={rows !== null && rows.length > 0 ? <span className={styles.hint}>X exits the highlighted row</span> : null}>
      {rows === null ? <p className={styles.empty}>What you hold is not known.</p> : null}
      {rows?.length === 0 ? <p className={styles.empty}>No open positions on {symbol}.</p> : null}
      {rows !== null && rows.length > 0 ? (
        <div className={styles.scroll}>
          <table className={styles.table} aria-label={`Open positions on ${symbol}`}>
            <thead><tr><th>Trade</th><th>Contract</th><th>Qty</th><th>Entry</th><th>Bid</th><th>P&amp;L</th><th>Protection</th><th><span className={styles.sr}>Actions</span></th></tr></thead>
            <tbody>{rows.map((p) => <Row key={p.trade_id} p={p} {...each} />)}</tbody>
          </table>
        </div>
      ) : null}
    </Panel>
  )
}
