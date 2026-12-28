import type { BookLoss, Today } from '@/contract/types'
import { percentDown } from '@/shared/decimal'
import { amountSign, amountText, toneOfSign } from '@/shared/figures'
import { useShell } from '@/shared/shell'
import { BOOK_NAMES, type Book } from '../logic/words'
import styles from './Board.module.css'
interface Figure { readonly key: string; readonly label: string; readonly value: string; readonly note: string | null; readonly tone: string; readonly to: string }
const NOT_COUNTED = 'Intellect does not count these yet.'
function lossFigure(loss: BookLoss | null): Figure {
  const base = { key: 'loss', label: 'Daily loss used', to: 'portfolio-risk', tone: 'muted' }
  if (loss === null) return { ...base, value: '—', note: 'not known yet' }
  const of = `of ${amountText(loss.limit, false)}`
  if (loss.loss === null) return { ...base, value: '—', note: `${of}: Intellect cannot count it now` }
  const note = loss.used_pct === null ? 'a limit of 0 refuses every entry' : `${percentDown(loss.used_pct)} of the limit`
  return { ...base, value: `${amountText(loss.loss, false)} ${of}`, note }
}
function figures(today: Today | null, loss: BookLoss | null): Figure[] {
  const known = (n: number | undefined): string => (n === undefined ? '—' : String(n))
  return [
    { key: 'result', label: "Today's result", value: today === null ? '—' : amountText(today.net_pnl), note: 'realized and open', tone: today === null ? 'muted' : toneOfSign(amountSign(today.net_pnl)), to: 'portfolio-risk' },
    lossFigure(loss),
    { key: 'positions', label: 'Open positions', value: known(today?.open_positions), note: today === null ? null : `${String(today.protected_positions)} protected`, tone: 'muted', to: 'positions' },
    { key: 'orders', label: 'Working orders', value: known(today?.working_orders), note: null, tone: 'muted', to: 'positions' },
    { key: 'spreads', label: 'Open spreads', value: '—', note: NOT_COUNTED, tone: 'muted', to: 'spread-manager' },
    { key: 'week', label: 'Plan week', value: '—', note: NOT_COUNTED, tone: 'muted', to: 'wealth' },
  ]
}
interface Props { readonly today: Today | null; readonly loss: BookLoss | null; readonly book: Book | null }
/** The day at a glance in the book that automated entries go to; each figure opens the page that owns it. */
export function TodayStrip({ today, loss, book }: Props) {
  const { go } = useShell()
  return (
    <section className={styles.card} aria-label="The day at a glance">
      <header><h2>Today · {book === null ? 'book not known' : BOOK_NAMES[book]}</h2></header>
      <ul className={styles.today}>
        {figures(today, loss).map((f) => (
          <li key={f.key}>
            <button type="button" data-tone={f.tone} onClick={() => { go(f.to) }} title={`Open ${f.label}`}>
              <span>{f.label}</span><b>{f.value}</b>{f.note === null ? null : <small>{f.note}</small>}
            </button>
          </li>
        ))}
      </ul>
    </section>
  )
}
