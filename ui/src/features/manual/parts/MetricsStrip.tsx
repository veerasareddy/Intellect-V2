import type { Venue, VixLevel } from '@/contract/types'
import { venueName } from '@/shared/figures'
import { books } from '@/shared/positions/books'
import { money, toneOf } from '@/shared/positions/words'
import type { Book } from '../useBook'
import { RuleGauges } from './RuleGauges'
import styles from './MetricsStrip.module.css'

function Metric({ label, value, tone }: { label: string; value: string; tone?: string | undefined }) {
  return <div className={styles.metric} data-tone={tone}><span>{label}</span><strong>{value}</strong></div>
}

/** The accounts the engine names, broker by broker. */
function Venues({ venues }: { readonly venues: readonly Venue[] | null }) {
  return (
    <div className={styles.venues}>
      <div className={styles.chips}>
        {(venues ?? []).map((v) => (
          <span key={v.id} className={styles.venue} data-linked={v.accounts.length > 0} data-state={v.state ?? undefined}>
            <b>{venueName(v.id)}</b><em>{v.accounts.length === 0 ? 'not set up' : (v.state ?? '—')}</em>
          </span>
        ))}
      </div>
      {venues === null ? <p className={styles.split}>The brokers are not known.</p> : null}
    </div>
  )
}

/** The figures of one book: a dry run is never added to what is at a broker. */
function Totals({ book }: { readonly book: Book }) {
  if (book.data === null) return <><Metric label="Net P/L" value="—" /><Metric label="Positions" value="—" /><Metric label="Orders" value="—" /></>
  const old = book.old ? ' (old)' : ''
  return books(book.data.totals).map(({ label, totals }) => {
    const of = label === null ? '' : ` · ${label}`
    return (
      <span key={label ?? 'one'} className={styles.book}>
        <Metric label={`Net P/L${of}${old}`} value={money(totals.net_pnl, { sign: true })} tone={book.old ? undefined : toneOf(totals.net_pnl)} />
        <Metric label={`Positions${of}${old}`} value={String(totals.positions)} />
        <Metric label={`Orders${of}${old}`} value={String(totals.working_orders)} />
      </span>
    )
  })
}

/** The day at a glance beside the ticket: P&L, positions, orders, the VIX regime, the trend decision and the brokers. */
export function MetricsStrip({ book, vix, vixQuality }: { readonly book: Book; readonly vix: VixLevel | null; readonly vixQuality: string | null }) {
  return (
    <div className={styles.strip}>
      <Totals book={book} />
      <Metric label="Ticket capital" value="—" />
      <RuleGauges vix={vix} vixQuality={vixQuality} />
      <Venues venues={book.venues} />
    </div>
  )
}
