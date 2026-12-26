import { useEffect, useId, useRef, useState } from 'react'
import { DEFAULT_INDICATORS, type Indicators } from '@/shared/chart/indicators'
import { written } from '@/shared/decimal'
import { Stale } from '@/shared/Stale'
import { noChain, type Contract } from '../logic/market'
import { CHAIN_MS, type ChainFeed, type Market } from '../useMarket'
import { EngineChart, type Timeframe } from './EngineChart'
import styles from './StrikeChartModal.module.css'

interface ModalProps { readonly open: boolean; readonly market: Market; readonly chain: ChainFeed; readonly symbol: string; readonly currency: string; readonly zone: string; readonly contract: Contract | null; readonly onClose: () => void }

function Body({ market, chain, symbol, currency, zone, contract }: { market: Market; chain: ChainFeed; symbol: string; currency: string; zone: string; contract: Contract }) {
  const [frame, setFrame] = useState<Timeframe>('2m')
  const [on, setOn] = useState<Indicators>({ ...DEFAULT_INDICATORS, ema8: true })
  const { option } = contract
  return (
    <>
      <div className={styles.head}>
        <strong>{contract.label}</strong><span className={styles.delta}>Δ {written(option.delta)}</span>
        <span>B <b data-side="bid">{written(option.bid)}</b></span><span>A <b data-side="ask">{written(option.ask)}</b></span><span>Mid <b>{written(option.mid)}</b></span>
      </div>
      <Stale asked={chain} everyMs={CHAIN_MS} className={styles.stale} />
      <EngineChart market={market} symbol={symbol} contractId={contract.contractId} frame={frame} on={on} currency={currency} zone={zone} height={430} moxyHeight={150} onFrame={setFrame} onToggle={(key) => { setOn((o) => ({ ...o, [key]: !o[key] })) }} />
    </>
  )
}

/** The chosen contract's own chart, large (REQ-UI-016's chart button): candles, the lines you choose, and Moxy, with the live quote above. Esc closes it. */
export function StrikeChartModal({ open, market, chain, symbol, currency, zone, contract, onClose }: ModalProps) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) dialog.showModal()
    if (!open && dialog.open) dialog.close()
  }, [open])
  const noPrices = noChain(symbol, chain, market.known, market.readiness.problem)?.text ?? 'Intellect has no prices of this strike, so there is no chart of it.'
  const why = market.engine === null ? 'This chart needs the Intellect app.' : noPrices
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onClose() }}>
      <header className={styles.top}><h2 id={titleId}>Strike chart</h2><button type="button" onClick={onClose} aria-label="Close the strike chart">✕</button></header>
      {open && contract ? <Body market={market} chain={chain} symbol={symbol} currency={currency} zone={zone} contract={contract} /> : null}
      {open && !contract ? <p className={styles.empty} role="status">{why}</p> : null}
    </dialog>
  )
}
