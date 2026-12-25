import type { SpreadSetup } from '@/data/spreads'
import { Preview } from './Preview'
import { PriceFields } from './PriceFields'
import { SizeFields } from './SizeFields'
import { StrikeFields } from './StrikeFields'
import { StructurePicker } from './StructurePicker'
import { TicketFooter } from './TicketFooter'
import { useTicket } from './useTicket'
import styles from './Ticket.module.css'
interface Props { readonly setup: SpreadSetup; readonly realMoney: boolean; readonly onPlaced: (tradeId: string | null) => void }
/**
 * The spread ticket (REQ-UI-028, D-39), opened from Quick spread in a side drawer: pick a structure, the strikes, the price and how much to risk, and see the spread the
 * engine builds from the live chain with what it makes and loses at expiry. Two presses send it, as one combo order. The page only asks.
 */
export function Ticket({ setup, realMoney, onPlaced }: Props) {
  const t = useTicket(setup, onPlaced)
  const currency = setup.instruments.find((i) => i.symbol === t.form.symbol)?.currency ?? 'USD'
  const shown = t.staged ? { status: 'ready' as const, request: t.staged.request, result: t.staged.result, pending: false } : t.check
  const result = shown.status === 'ready' ? shown.result : null
  return (
    <section className={styles.ticket} data-real={realMoney} aria-label="New spread">
      {realMoney ? <h2 className={styles.title}>REAL ORDER · New spread</h2> : null}
      <div className={styles.scroll}>
        <StructurePicker setup={setup} value={t.form.structure} onChange={(structure) => { t.change({ structure, shift: 0 }) }} />
        <StrikeFields setup={setup} form={t.form} onChange={t.change} onSymbol={t.changeSymbol} />
        <PriceFields form={t.form} result={result} currency={currency} onChange={t.change} />
        <SizeFields setup={setup} form={t.form} result={result} currency={currency} onChange={t.change} />
        <Preview state={shown} currency={currency} />
      </div>
      <TicketFooter check={t.check} staged={t.staged} busy={t.busy} notice={t.notice} realMoney={realMoney} currency={currency} onReview={t.review} onBack={t.back} onSend={t.send} />
    </section>
  )
}
