import { useEffect, useId, useRef, useState } from 'react'
import type { OptionView } from '@/data/manual'
import { useBars } from '../useBars'
import { DEFAULT_INDICATORS, type Indicators } from '@/shared/chart/indicators'
import { CandleChart } from '@/shared/chart/CandleChart'
import { ChartToolbar } from '@/shared/chart/ChartToolbar'
import styles from './StrikeChartModal.module.css'
interface ModalProps { readonly open: boolean; readonly symbol: string; readonly currency: string; readonly zone: string; readonly option: OptionView | null; readonly onClose: () => void }
function Body({ symbol, currency, zone, option }: { symbol: string; currency: string; zone: string; option: OptionView }) {
  const [frame, setFrame] = useState('2m')
  const [on, setOn] = useState<Indicators>({ ...DEFAULT_INDICATORS, ema8: true })
  const feed = useBars(symbol, frame, option.contract_id)
  const bars = feed.state === 'ready' ? feed.value : null
  return (
    <>
      <div className={styles.head}>
        <strong>{option.label}</strong><span className={styles.delta}>Δ {option.delta.toFixed(2)}</span>
        <span>B <b data-side="bid">{option.bid.toFixed(2)}</b></span><span>A <b data-side="ask">{option.ask.toFixed(2)}</b></span><span>Mid <b>{option.mid.toFixed(2)}</b></span>
      </div>
      <ChartToolbar frames={bars?.frames ?? [frame]} frame={frame} on={on} onFrame={setFrame} onToggle={(key) => { setOn((o) => ({ ...o, [key]: !o[key] })) }} volumeNote={bars?.volume_note} />
      {bars ? <CandleChart bars={bars} currency={currency} zone={zone} on={on} height={430} moxyHeight={150} /> : <p className={styles.empty} role="status">{feed.state === 'failed' ? 'The chart could not be loaded.' : 'Loading the chart…'}</p>}
    </>
  )
}
/** The loaded contract's own chart, large (REQ-UI-016's chart button): candles, the lines you choose, and Moxy, with the live quote above. Esc closes it. */
export function StrikeChartModal({ open, symbol, currency, zone, option, onClose }: ModalProps) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) dialog.showModal()
    if (!open && dialog.open) dialog.close()
  }, [open])
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onClose() }}>
      <header className={styles.top}><h2 id={titleId}>Strike chart</h2><button type="button" onClick={onClose} aria-label="Close the strike chart">✕</button></header>
      {open && option ? <Body symbol={symbol} currency={currency} zone={zone} option={option} /> : null}
    </dialog>
  )
}
