import { percentWritten, written } from '@/shared/decimal'
import { ageText } from '../logic/format'
import type { Contract } from '../logic/market'
import { DELTA_PRESETS, type Right } from '../logic/ticket'
import parts from './TicketParts.module.css'
import styles from './TicketTop.module.css'

interface TopProps {
  readonly contract: Contract | null
  readonly symbol: string
  readonly strike: number | null
  readonly right: Right
  readonly delta: number | null
  readonly onRight: (r: Right) => void
  readonly onDelta: (d: number) => void
  readonly onChart: () => void
}

function Quoted({ contract, strike }: Pick<TopProps, 'contract' | 'strike'>) {
  if (contract === null) return <span>{strike === null ? 'Click a bid or ask in the chain, or press 1–5' : 'The chain has no contract for this strike now.'}</span>
  const o = contract.option
  // The age is as of the chain's answer; the chain panel says when that answer is old.
  const age = o.age_ms === null ? null : <><i data-fresh={o.age_ms < 1000}>{ageText(o.age_ms).toUpperCase()}</i> · </>
  return <span>{age}Δ {written(o.delta)} · IV {percentWritten(o.iv)} · bid {written(o.bid)} / ask {written(o.ask)}</span>
}

/** Call or put, the loaded strike large, its quote, and the five delta presets. */
export function TicketTop({ contract, symbol, strike, right, delta, onRight, onDelta, onChart }: TopProps) {
  return (
    <div className={`${parts.section} ${styles.top}`}>
      <div className={styles.head}>
        <span role="group" aria-label="Right" className={styles.sides}>
          <button type="button" className={styles.side} data-right="C" aria-pressed={right === 'C'} onClick={() => { onRight('C') }}>CALL <kbd>C</kbd></button>
          <button type="button" className={styles.side} data-right="P" aria-pressed={right === 'P'} onClick={() => { onRight('P') }}>PUT <kbd>P</kbd></button>
        </span>
        <div className={styles.strike} aria-label="Loaded contract">
          <strong>{contract?.label ?? `${symbol} ${strike === null ? '—' : String(strike)}`}</strong>
          <Quoted contract={contract} strike={strike} />
        </div>
        <button type="button" className={styles.chart} disabled={contract === null} onClick={onChart} title="Open this contract's chart, large">📈</button>
      </div>
      <div className={parts.row} role="group" aria-label="Delta preset">
        <span className={parts.label}>Δ</span>
        <span className={styles.deltas}>{DELTA_PRESETS.map((d, i) => <button key={d} type="button" className={parts.chip} aria-pressed={d === delta} onClick={() => { onDelta(d) }}>{d.toFixed(2)}<kbd>{i + 1}</kbd></button>)}</span>
      </div>
    </div>
  )
}
