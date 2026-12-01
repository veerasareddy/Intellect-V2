import { useId, useState } from 'react'
import type { TradeStudy } from '@/data/tradeStudy'
import { CandleChart } from '@/shared/chart/CandleChart'
import { clockSeconds, zoneAbbreviation } from '@/shared/chart/chartText'
import { ChartToolbar } from '@/shared/chart/ChartToolbar'
import { DEFAULT_INDICATORS, type Indicators } from '@/shared/chart/indicators'
import { DirectionChip } from '@/shared/DirectionChip'
import { formatMoney } from '@/shared/money'
import { PnlPill } from '@/shared/PnlPill'
import { useModal } from '@/shared/useModal'
import { howSteps } from './how'
import { instrumentMarks, optionMarks } from './marks'
import { useStudy } from './useStudy'
import styles from './TradeStudyDialog.module.css'
/** The instrument is read on the 15-minute Heikin-Ashi chart with its Hull moving average (21); the option on its own 2-minute chart with the Manual page's standard lines. */
const INSTRUMENT_LINES: Indicators = { ...DEFAULT_INDICATORS, ha: true, hma21: true, ema21: false, ema50: false, moxy: false }
const OPTION_LINES: Indicators = { ...DEFAULT_INDICATORS, ha: true, ema8: true }
const toggle = (set: (f: (o: Indicators) => Indicators) => void) => (key: keyof Indicators): void => { set((o) => ({ ...o, [key]: !o[key] })) }
function When({ s, at }: { s: TradeStudy; at: string }) {
  return <>{clockSeconds(at, s.zone)} {zoneAbbreviation(s.zone, at)}</>
}
function Panel({ title, note, children }: { title: string; note: string; children: React.ReactNode }) {
  return <section className={styles.panel} aria-label={title}><header><h3>{title}</h3><span>{note}</span></header>{children}</section>
}
function Charts({ s }: { s: TradeStudy }) {
  const [slow, setSlow] = useState<Indicators>(INSTRUMENT_LINES)
  const [fast, setFast] = useState<Indicators>(OPTION_LINES)
  return (
    <>
      <Panel title={`${s.symbol} · ${s.underlying.frame} Heikin-Ashi with Hull MA 21`} note={`The instrument. Bought ${clockSeconds(s.entry.t, s.zone)}, sold ${clockSeconds(s.exit.t, s.zone)} (${zoneAbbreviation(s.zone, s.exit.t)}).`}>
        <ChartToolbar frames={[s.underlying.frame]} frame={s.underlying.frame} on={slow} onFrame={() => undefined} onToggle={toggle(setSlow)} volumeNote={s.underlying.bars.volume_note} />
        {s.underlying.covered ? null : <p className={styles.gap}>The bars kept no longer reach back to the buy, so it is not drawn.</p>}
        <CandleChart bars={s.underlying.bars} currency={s.currency} zone={s.zone} on={slow} height={270} moxyHeight={90} marks={instrumentMarks(s)} />
      </Panel>
      <Panel title={`${s.contract_label} · ${s.option.frame} option chart`} note="The option itself, with the Manual page's standard lines and Moxy.">
        <ChartToolbar frames={[s.option.frame]} frame={s.option.frame} on={fast} onFrame={() => undefined} onToggle={toggle(setFast)} volumeNote={s.option.bars.volume_note} />
        {s.option.covered ? null : <p className={styles.gap}>The bars kept no longer reach back to the buy, so it is not drawn.</p>}
        <CandleChart bars={s.option.bars} currency={s.currency} zone={s.zone} on={fast} height={300} moxyHeight={110} marks={optionMarks(s)} />
      </Panel>
    </>
  )
}
function Summary({ s }: { s: TradeStudy }) {
  return (
    <>
      <div className={styles.head}>
        <strong>{s.contract_label}</strong><DirectionChip direction={s.direction} words="option" />
        <span>{s.qty} {s.qty === 1 ? 'contract' : 'contracts'}</span>
        <span>Bought <b>{formatMoney(s.entry.option_price, s.currency)}</b> at <When s={s} at={s.entry.t} /></span>
        <span>Sold <b>{formatMoney(s.exit.option_price, s.currency)}</b> at <When s={s} at={s.exit.t} /></span>
        <PnlPill pnl={s.pnl} text={`${formatMoney(s.pnl, s.currency, { sign: true })}${s.return_pct === null ? '' : ` (${s.return_pct > 0 ? '+' : ''}${s.return_pct.toFixed(1)}%)`}`} />
      </div>
      <ol className={styles.steps} aria-label="How the trade was taken">{howSteps(s).map((st) => <li key={st.title}><b>{st.title}</b> {st.text}</li>)}</ol>
    </>
  )
}
/**
 * A closed trade to learn from: how it was taken (what started it, what checked it, how it was protected, how it ended), the instrument's
 * 15-minute Heikin-Ashi chart with its Hull moving average, and the option's own 2-minute chart, each with the buy and the sell drawn on it.
 */
export function TradeStudyDialog({ tradeId, onClose }: { tradeId: string; onClose: () => void }) {
  const ref = useModal(true)
  const titleId = useId()
  const feed = useStudy(tradeId)
  const study = feed.state === 'ready' ? feed.value : null
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onClose() }}>
      <header className={styles.top}><h2 id={titleId}>How trade {tradeId} was taken</h2><button type="button" onClick={onClose} aria-label="Close the study">✕</button></header>
      {study ? <><Summary s={study} /><Charts s={study} /></> : <p className={styles.empty} role="status">{feed.state === 'failed' ? 'This trade’s charts could not be loaded.' : 'Loading the charts…'}</p>}
    </dialog>
  )
}
