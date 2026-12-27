import { useId, useState } from 'react'
import { CandleChart } from '@/shared/chart/CandleChart'
import { clockSeconds, zoneAbbreviation } from '@/shared/chart/chartText'
import { ChartToolbar } from '@/shared/chart/ChartToolbar'
import { DEFAULT_INDICATORS, type Indicators } from '@/shared/chart/indicators'
import { DirectionChip } from '@/shared/DirectionChip'
import { formatMoney } from '@/shared/money'
import { PnlPill } from '@/shared/PnlPill'
import { useModal } from '@/shared/useModal'
import { howSteps } from './how'
import { instrumentMarks, optionMarks, priceDecimals } from './marks'
import type { StudyMoment, StudyView } from './view'
import styles from './TradeStudyDialog.module.css'

/** The instrument is read on the 15-minute Heikin-Ashi chart with its Hull moving average (21); the option on its own 2-minute chart with the Manual page's standard lines. */
const INSTRUMENT_LINES: Indicators = { ...DEFAULT_INDICATORS, ha: true, hma21: true, ema21: false, ema50: false, moxy: false }
const OPTION_LINES: Indicators = { ...DEFAULT_INDICATORS, ha: true, ema8: true }
const toggle = (set: (f: (o: Indicators) => Indicators) => void) => (key: keyof Indicators): void => { set((o) => ({ ...o, [key]: !o[key] })) }
const NOT_COVERED = 'The bars kept no longer reach back to the buy, so it is not drawn.'

function Panel({ title, note, children }: { readonly title: string; readonly note: string; readonly children: React.ReactNode }) {
  return <section className={styles.panel} aria-label={title}><header><h3>{title}</h3><span>{note}</span></header>{children}</section>
}

const when = (s: StudyView, at: StudyMoment | null): string => (at === null ? '—' : clockSeconds(at.t, s.zone))

function instrumentNote(s: StudyView): string {
  const zone = s.entry === null ? '' : ` (${zoneAbbreviation(s.zone, (s.exit ?? s.entry).t)})`
  const unmarked = s.fills.every((f) => f.instrumentPrice === null) ? ' Its price at each fill is not recorded, so no arrow is drawn.' : ''
  return `The instrument. Bought ${when(s, s.entry)}, sold ${when(s, s.exit)}${zone}.${unmarked}`
}

function Charts({ s, charts }: { readonly s: StudyView; readonly charts: NonNullable<StudyView['charts']> }) {
  const [slow, setSlow] = useState<Indicators>(INSTRUMENT_LINES)
  const [fast, setFast] = useState<Indicators>(OPTION_LINES)
  const { instrument, option } = charts
  return (
    <>
      <Panel title={`${s.symbol} · ${instrument.frame} Heikin-Ashi with Hull MA 21`} note={instrumentNote(s)}>
        <ChartToolbar frames={[instrument.frame]} frame={instrument.frame} on={slow} onFrame={() => undefined} onToggle={toggle(setSlow)} volumeNote={instrument.volumeNote} />
        {instrument.covered ? null : <p className={styles.gap}>{NOT_COVERED}</p>}
        <CandleChart bars={instrument.bars} currency={s.currency} zone={s.zone} on={slow} height={270} moxyHeight={90} marks={instrumentMarks(s)} />
      </Panel>
      <Panel title={`${s.contractLabel} · ${option.frame} option chart`} note="The option itself, with the Manual page's standard lines and Moxy.">
        <ChartToolbar frames={[option.frame]} frame={option.frame} on={fast} onFrame={() => undefined} onToggle={toggle(setFast)} volumeNote={option.volumeNote} />
        {option.covered ? null : <p className={styles.gap}>{NOT_COVERED}</p>}
        <CandleChart bars={option.bars} currency={s.currency} zone={s.zone} on={fast} height={300} moxyHeight={110} marks={optionMarks(s)} />
      </Panel>
    </>
  )
}

function Moment({ s, word, at }: { readonly s: StudyView; readonly word: string; readonly at: StudyMoment | null }) {
  if (at === null) return <span>{word} —</span>
  return <span>{word} <b>{at.price === null ? '—' : formatMoney(at.price, s.currency, { decimals: priceDecimals(at.price) })}</b> at {clockSeconds(at.t, s.zone)} {zoneAbbreviation(s.zone, at.t)}</span>
}

function Summary({ s }: { readonly s: StudyView }) {
  return (
    <>
      <div className={styles.head}>
        <strong>{s.contractLabel}</strong><DirectionChip direction={s.direction} words="option" />
        <span>{s.qty} {s.qty === 1 ? 'contract' : 'contracts'}</span>
        <Moment s={s} word="Bought" at={s.entry} />
        <Moment s={s} word="Sold" at={s.exit} />
        {s.result === null ? null : <PnlPill pnl={s.result.sign} text={s.result.text} />}
      </div>
      <ol className={styles.steps} aria-label="How the trade was taken">{howSteps(s).map((st) => <li key={st.title}><b>{st.title}</b> {st.text}</li>)}</ol>
    </>
  )
}

function Body({ s }: { readonly s: StudyView }) {
  return (
    <>
      <Summary s={s} />
      {s.charts === null
        ? <p className={styles.empty} role="status">The bars of this trade are no longer kept, so there are no charts to study.</p>
        : <Charts s={s} charts={s.charts} />}
    </>
  )
}

interface Props {
  readonly tradeId: string
  /** Null until it has arrived; `problem` says why it has not. */
  readonly study: StudyView | null
  readonly problem: string | null
  readonly onClose: () => void
  /** Said above a study that may be old. */
  readonly old?: React.ReactNode
}

/**
 * A closed trade to learn from: how it was taken (what started it, what checked it, how it was protected, how it ended), the instrument's
 * 15-minute Heikin-Ashi chart with its Hull moving average, and the option's own 2-minute chart, each with the buy and the sell drawn on it.
 */
export function TradeStudyDialog({ tradeId, study, problem, onClose, old }: Props) {
  const ref = useModal(true)
  const titleId = useId()
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onClose() }}>
      <header className={styles.top}><h2 id={titleId}>How trade {tradeId} was taken</h2><button type="button" onClick={onClose} aria-label="Close the study">✕</button></header>
      {study ? <>{old}<Body s={study} /></> : <p className={styles.empty} role="status">{problem ?? 'Loading the charts…'}</p>}
    </dialog>
  )
}
