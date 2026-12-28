import { useState } from 'react'
import type { Trade } from '@/contract/types'
import type { StudiesEngine } from '@/data/studies'
import { DirectionChip } from '@/shared/DirectionChip'
import { percentWritten } from '@/shared/decimal'
import { formatHold } from '@/shared/duration'
import { etDateTime } from '@/shared/etTime'
import { exitView } from '@/shared/exits'
import { amountSign, amountText, priceWritten, toneOfSign } from '@/shared/figures'
import { Icon } from '@/shared/Icon'
import { PnlPill } from '@/shared/PnlPill'
import { TradeLink } from '@/shared/TradeLink'
import { BOOK, brokerText, contractText, receiptText } from '../logic/tradeWords'
import { TradeStudy } from '../study/TradeStudy'
import styles from './TradeLog.module.css'

const COLUMNS = ['#', 'Contract', 'Strategy', 'Dir', 'Qty', 'Entry', 'Exit', 'P/L', '%', 'Entered (ET)', 'Held', 'Broker', 'Closed by', 'Receipt', 'Study'] as const

function Result({ t }: { t: Trade }) {
  const share = t.return_on_premium_pct
  return (
    <>
      <td className={styles.num}>{t.net === null ? '—' : <PnlPill pnl={amountSign(t.net)} text={amountText(t.net)} />}</td>
      <td className={styles.pct} data-tone={share === null ? 'none' : toneOfSign(Number(share))} title="Return on premium">{share === null ? '—' : `${Number(share) > 0 ? '+' : ''}${percentWritten(share)}`}</td>
    </>
  )
}

function Row({ t, onStudy }: { t: Trade; onStudy: (id: string) => void }) {
  const exit = exitView(t.exit_reason)
  const currency = t.net?.currency ?? null
  return (
    <tr>
      <td className={styles.ref}><TradeLink id={t.trade_id} /><span className={styles.book}>{BOOK[t.book]}</span></td>
      <td className={styles.contract}>{contractText(t)}</td>
      <td className={styles.strategy} title={t.strategy?.name}>{t.strategy?.name ?? '—'}</td>
      <td>{t.contract === null ? '—' : <DirectionChip direction={t.contract.side} words="option" />}</td>
      <td className={styles.num}>{t.qty}</td>
      <td className={styles.num}>{priceWritten(t.entry_px, currency)}</td>
      <td className={styles.num}>{priceWritten(t.exit_px, currency)}</td>
      <Result t={t} />
      <td className={styles.when}>{etDateTime(t.opened, { zone: false })}</td>
      <td className={styles.when}>{formatHold(t.hold_s)}</td>
      <td className={styles.broker}>{brokerText(t)}</td>
      <td className={styles.exit}><span aria-hidden="true">{exit.icon}</span> {exit.label}</td>
      <td className={styles.receipt} data-status={t.receipt?.status}>{receiptText(t)}{t.receipt?.status === 'VOID' ? ' (not counted)' : ''}</td>
      <td className={styles.study}><button type="button" className={styles.brain} aria-label={`Study trade ${t.trade_id}: how it was taken`} title="How was this trade taken? See it on the charts." onClick={() => { onStudy(t.trade_id) }}><Icon name="brain" size={18} /></button></td>
    </tr>
  )
}

export function TradeLog({ trades, studies, changes }: { readonly trades: readonly Trade[]; readonly studies: StudiesEngine; readonly changes: number }) {
  const [studying, setStudying] = useState<string | null>(null)
  return (
    <div className={styles.wrap}>
      <table className={styles.table}>
        <thead><tr>{COLUMNS.map((c) => <th key={c} scope="col">{c}</th>)}</tr></thead>
        <tbody>{trades.map((t) => <Row key={t.trade_id} t={t} onStudy={setStudying} />)}</tbody>
      </table>
      {studying === null ? null : <TradeStudy engine={studies} tradeId={studying} changes={changes} onClose={() => { setStudying(null) }} />}
    </div>
  )
}
