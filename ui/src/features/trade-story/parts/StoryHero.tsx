import type { Trade } from '@/contract/types'
import { percentWritten, plainWord } from '@/shared/decimal'
import { DirectionChip } from '@/shared/DirectionChip'
import { formatHold } from '@/shared/duration'
import { exitView } from '@/shared/exits'
import { pnlTone } from '@/shared/tone'
import { TradeRef } from '@/shared/TradeRef'
import { amountSign, amountText, stateOf } from '../logic/tradeWords'
import { priceText } from '../logic/values'
import { BOOK, contractWords } from '../logic/words'
import { DryBadge } from './DryBadge'
import { StageChip } from './StageChip'
import styles from './StoryHero.module.css'

function Pill({ label, value }: { readonly label: string; readonly value: string }) {
  return <div className={styles.pill}><span className={styles.label}>{label}</span><span className={styles.value}>{value}</span></div>
}

/** How it ended, or where it stands. */
function outcome(t: Trade, expired: string | null): string {
  if (expired !== null) return expired
  if (t.state === 'ABANDONED') return t.not_sent?.message ?? stateOf(t).label
  return t.exit_reason === null ? stateOf(t).label : exitView(t.exit_reason).label
}

const returned = (share: string | null): string => (share === null ? '' : `${Number(share) > 0 ? '+' : ''}${percentWritten(share)} on premium`)

interface Props {
  readonly trade: Trade
  readonly currency: string | null
  /** How it ended at expiry, from the journal; null where it did not. */
  readonly expired: string | null
  /** The owner manages the trade, and the engine does not. */
  readonly managed: boolean
}

/** What stands beside the outcome: who has to act, and what is not yet sure. */
function Notes({ trade, managed }: { readonly trade: Trade; readonly managed: boolean }) {
  const open = trade.closed === null
  return (
    <>
      {managed && open ? <div className={styles.note}>You manage this trade now.</div> : null}
      {trade.reconciling ? <div className={styles.note}>Being checked with the broker</div> : null}
    </>
  )
}

/** The whole trade in one line: what it was, how it ended, and the result. */
export function StoryHero({ trade: t, currency, expired, managed }: Props) {
  const tone = pnlTone(amountSign(t.net))
  return (
    <header className={styles.hero} data-tone={tone}>
      <div className={styles.who}>
        <div className={styles.line}>
          <TradeRef id={t.trade_id} large />
          {t.contract === null ? null : <DirectionChip direction={t.contract.side} words="option" />}
          <StageChip trade={t} />
          <DryBadge book={t.book} />
        </div>
        <div className={styles.contract}>{t.contract === null ? (t.other_contract ?? '—') : contractWords(t.contract)}</div>
        <div className={styles.result}>{outcome(t, expired)}</div>
        <Notes trade={t} managed={managed} />
      </div>
      <div className={styles.pnl}>
        <div className={styles.amount} data-tone={tone}>{amountText(t.net)}</div>
        <div className={styles.pct}>{returned(t.return_on_premium_pct)}</div>
        {t.receipt?.status === 'VOID' ? <div className={styles.pct}>Void: not counted in any figure</div> : null}
      </div>
      <div className={styles.pills}>
        <Pill label="Entry" value={priceText(t.entry_px, currency)} />
        <Pill label="Exit" value={priceText(t.exit_px, currency)} />
        <Pill label="Qty" value={t.qty} />
        <Pill label="Held" value={formatHold(t.hold_s)} />
        <Pill label="Book" value={BOOK[t.book]} />
        <Pill label="Receipt" value={t.receipt === null ? '—' : plainWord(t.receipt.status)} />
      </div>
    </header>
  )
}
