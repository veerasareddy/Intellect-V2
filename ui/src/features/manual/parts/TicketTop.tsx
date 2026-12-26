import type { OptionView } from '@/data/manual'
import { ageText } from '../logic/format'
import { DELTA_PRESETS, type Right } from '../logic/ticket'
import parts from './TicketParts.module.css'
import styles from './TicketTop.module.css'
interface TopProps { readonly option: OptionView | null; readonly symbol: string; readonly strike: number | null; readonly right: Right; readonly delta: number; /** The quote is of the old sample data, so its age is not said. */ readonly oldPrices: boolean; readonly onRight: (r: Right) => void; readonly onDelta: (d: number) => void; readonly onChart: () => void }
/** Call or put, the loaded strike large, how fresh its quote is, and the five delta presets. */
export function TicketTop({ option, symbol, strike, right, delta, oldPrices, onRight, onDelta, onChart }: TopProps) {
  return (
    <div className={`${parts.section} ${styles.top}`}>
      <div className={styles.head}>
        <span role="group" aria-label="Right" className={styles.sides}>
          <button type="button" className={styles.side} data-right="C" aria-pressed={right === 'C'} onClick={() => { onRight('C') }}>CALL <kbd>C</kbd></button>
          <button type="button" className={styles.side} data-right="P" aria-pressed={right === 'P'} onClick={() => { onRight('P') }}>PUT <kbd>P</kbd></button>
        </span>
        <div className={styles.strike} aria-label="Loaded contract">
          <strong>{option ? option.label : `${symbol} ${strike === null ? '—' : String(strike)}`}</strong>
          <span>{option ? <>{oldPrices ? null : <><i data-fresh={option.age_ms < 1000}>{ageText(option.age_ms).toUpperCase()}</i> · </>}Δ {option.delta.toFixed(2)} · IV {option.iv.toFixed(1)}% · spread {(option.ask - option.bid).toFixed(2)}</> : strike === null ? 'Click a bid or ask in the chain, or press 1–5' : 'The old sample data has no price for this strike.'}</span>
        </div>
        <button type="button" className={styles.chart} disabled={option === null} onClick={onChart} title="Open this contract's chart, large">📈</button>
      </div>
      <div className={parts.row} role="group" aria-label="Delta preset">
        <span className={parts.label}>Δ</span>
        <span className={styles.deltas}>{DELTA_PRESETS.map((d, i) => <button key={d} type="button" className={parts.chip} aria-pressed={d === delta} onClick={() => { onDelta(d) }}>{d.toFixed(2)}<kbd>{i + 1}</kbd></button>)}</span>
      </div>
    </div>
  )
}
