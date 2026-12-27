import type { Trade } from '@/contract/types'
import { plainWord } from '@/shared/decimal'
import { DirectionChip } from '@/shared/DirectionChip'
import { PnlPill } from '@/shared/PnlPill'
import { pnlTone } from '@/shared/tone'
import { TradeRef } from '@/shared/TradeRef'
import { amountSign, amountText, stateOf } from '../logic/tradeWords'
import { spanText } from '../logic/delta'
import { priceText } from '../logic/values'
import { BOOK } from '../logic/words'
import { DryBadge } from './DryBadge'
import { StageChip } from './StageChip'
import styles from './TradeTable.module.css'

const COLUMNS = ['Trade #', 'Dir', 'Sym', 'Strategy', 'Scanner', 'Entry', 'Exit', 'P&L', 'Latency', 'Stage', 'Book'] as const
const RIGHT = new Set<string>(['Entry', 'Exit', 'P&L', 'Latency'])
/** An id of the engine is 36 characters: its end tells trades apart, and the whole of it is in the trade. */
const SHOWN = 8

/** Why a trade was not traded, where the engine says so. */
const why = (trade: Trade): string | undefined => (trade.state === 'ABANDONED' ? trade.not_sent?.message : undefined)

/** Where the trade is, its receipt, and what stands in its way. */
function Stage({ t }: { readonly t: Trade }) {
  return (
    <td>
      <StageChip trade={t} />
      {t.receipt === null ? null : <span className={styles.muted}> Receipt {plainWord(t.receipt.status)}</span>}
      {why(t) === undefined ? null : <div className={styles.muted}>{why(t)}</div>}
      {t.reconciling ? <div className={styles.muted}>Being checked with the broker</div> : null}
    </td>
  )
}

function Id({ t, onOpen }: { readonly t: Trade; readonly onOpen: (id: string) => void }) {
  const short = t.trade_id.length > SHOWN ? `…${t.trade_id.slice(-SHOWN)}` : t.trade_id
  return (
    <td className={styles.id}>
      <button type="button" className={styles.open} title={t.trade_id} aria-label={`Open trade ${t.trade_id}`} onClick={() => { onOpen(t.trade_id) }}><TradeRef id={short} /></button>
      <DryBadge book={t.book} />
    </td>
  )
}

/** The side and the instrument; a trade from outside has only its own words. */
function Contract({ t }: { readonly t: Trade }) {
  return (
    <>
      <td>{t.contract === null ? '—' : <DirectionChip direction={t.contract.side} words="option" />}</td>
      <td className={styles.symbol}>{t.contract?.instrument ?? t.other_contract ?? '—'}</td>
    </>
  )
}

function Net({ t }: { readonly t: Trade }) {
  return (
    <td className={styles.num}>
      {t.net === null ? '—' : <PnlPill pnl={amountSign(t.net)} text={amountText(t.net)} />}
      {t.receipt?.status === 'VOID' ? <div className={styles.muted}>Void: not counted</div> : null}
    </td>
  )
}

function Row({ t, onOpen }: { readonly t: Trade; readonly onOpen: (id: string) => void }) {
  const done = stateOf(t).group === 'completed'
  const currency = t.net?.currency ?? null
  return (
    <tr className={styles.row} data-tone={done ? pnlTone(amountSign(t.net)) : 'none'}>
      <Id t={t} onOpen={onOpen} />
      <Contract t={t} />
      <td className={styles.text}>{t.strategy?.name ?? '—'}</td>
      <td className={styles.muted}>{t.scanner?.name ?? '—'}</td>
      <td className={styles.num}>{priceText(t.entry_px, currency)}</td>
      <td className={styles.num}>{priceText(t.exit_px, currency)}</td>
      <Net t={t} />
      <td className={styles.num}>{t.signal_to_fill_ms === null ? '—' : spanText(t.signal_to_fill_ms)}</td>
      <Stage t={t} />
      <td className={styles.muted}>{BOOK[t.book]}</td>
    </tr>
  )
}

export function TradeTable({ trades, onOpen }: { readonly trades: readonly Trade[]; readonly onOpen: (id: string) => void }) {
  return (
    <table className={styles.table}>
      <thead><tr>{COLUMNS.map((c) => <th key={c} scope="col" data-right={RIGHT.has(c)}>{c}</th>)}</tr></thead>
      <tbody>{trades.map((t) => <Row key={t.trade_id} t={t} onOpen={onOpen} />)}</tbody>
    </table>
  )
}
