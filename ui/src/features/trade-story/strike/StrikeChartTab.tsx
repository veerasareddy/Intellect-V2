import { useState } from 'react'
import type { StrikeList } from '@/data/strikes'
import { Panel } from '@/shared/Panel'
import { Segmented } from '@/shared/Segmented'
import { useShell } from '@/shared/shell'
import { CandleChart } from '@/shared/chart/CandleChart'
import { ChartToolbar } from '@/shared/chart/ChartToolbar'
import { DEFAULT_INDICATORS, type Indicators } from '@/shared/chart/indicators'
import { nearest, onSide as onSide_, optionLabel, stateText, stepOf, type Side } from './logic/strikes'
import { useStrikeBars } from './useStrikeBars'
import { useStrikes } from './useStrikes'
import styles from './StrikeChartTab.module.css'
const SIDES = [{ key: 'CALL', label: 'Call' }, { key: 'PUT', label: 'Put' }] as const
const STARTING: Indicators = { ...DEFAULT_INDICATORS, ema8: true, ema21: true, ema50: true, sma18: true }
function Counts({ origins, side }: { origins: readonly string[]; side: Side }) {
  const live = origins.filter((o) => o === 'live').length, history = origins.filter((o) => o === 'vendor_hist').length
  return <p className={styles.counts} aria-label="Where the bars came from">Showing the latest {origins.length} bars · {history} stored history (shaded) · {live} seen live · {side === 'CALL' ? 'the call' : 'the put'} itself, not the index</p>
}
interface ChartProps { readonly list: StrikeList; readonly contract: string; readonly side: Side }
/** The chosen option's own bars, drawn with Heikin-Ashi, the averages and Moxy, and how much of it is stored history and how much was seen live. */
function Chart({ list, contract, side }: ChartProps) {
  const [frame, setFrame] = useState('2m')
  const [on, setOn] = useState<Indicators>(STARTING)
  const feed = useStrikeBars(list.symbol, frame, contract)
  const bars = feed.state === 'ready' ? feed.value : null
  return (
    <>
      <ChartToolbar frames={bars?.frames ?? [frame]} frame={frame} on={on} onFrame={setFrame} onToggle={(key) => { setOn((o) => ({ ...o, [key]: !o[key] })) }} volumeNote={bars?.volume_note} />
      {bars ? <CandleChart bars={bars} currency={list.currency} zone={list.zone} on={on} height={430} moxyHeight={150} shadeHistory /> : <p className={styles.note} role="status">{feed.state === 'failed' ? 'The chart could not be loaded.' : 'Loading the chart…'}</p>}
      {feed.state === 'ready' && feed.stale ? <p className={styles.warn} role="status">Showing the last bars received. The latest update failed.</p> : null}
      <Counts origins={bars?.origins ?? []} side={side} />
    </>
  )
}
/** A strike chosen from a decision arrives in the address; an empty one means none was chosen. */
const wanted = (id: string | null): string | null => (id === null || id === '' ? null : id)
interface PickerProps { readonly list: StrikeList; readonly symbol: string; readonly side: Side; readonly current: string; readonly onSymbol: (s: string) => void; readonly onSide: (s: Side) => void; readonly onStrike: (id: string) => void }
function Picker({ list, symbol, side, current, onSymbol, onSide, onStrike }: PickerProps) {
  const step = stepOf(list)
  return (
    <div className={styles.controls}>
      <Segmented label="Instrument" options={list.instruments.map((i) => ({ key: i, label: i }))} value={symbol} onChange={onSymbol} />
      <Segmented label="Side" options={SIDES} value={side} onChange={onSide} />
      <label>Strike <select value={current} onChange={(e) => { onStrike(e.target.value) }}>{onSide_(list, side).map((s) => <option key={s.contract_id} value={s.contract_id}>{optionLabel(s, list.atm, step)}</option>)}</select></label>
    </div>
  )
}
/** Any strike of any instrument, call or put, as its own chart with the same lines the scanners and the VOG read, so a decision in the log can be looked at on the chart behind it. */
export function StrikeChartTab() {
  const { params } = useShell()
  const [symbol, setSymbol] = useState(params.get('symbol') ?? 'SPX')
  const [side, setSide] = useState<Side>(params.get('side') === 'PUT' ? 'PUT' : 'CALL')
  const [picked, setPicked] = useState<string | null>(wanted(params.get('contract')))
  const feed = useStrikes(symbol)
  const list = feed.state === 'ready' ? feed.value : null
  const current = list ? (onSide_(list, side).find((s) => s.contract_id === picked) ?? nearest(list, side)) : null
  return (
    <Panel title="Strike chart" headerRight={<span className={styles.simulated}>SIMULATED DATA</span>}>
      {feed.state === 'failed' ? <p className={styles.bad} role="alert">Data unavailable. The strikes could not be loaded.</p> : null}
      {feed.state === 'loading' ? <p className={styles.note} role="status">Loading the strikes…</p> : null}
      {list && current ? (
        <>
          <Picker list={list} symbol={symbol} side={side} current={current.contract_id} onSymbol={(s) => { setSymbol(s); setPicked(null) }} onSide={(s) => { setSide(s); setPicked(null) }} onStrike={setPicked} />
          <p className={styles.state} data-complete={current.state === 'COMPLETE'}>{stateText(current.state)} · {current.bars} two-minute bars stored{current.state === 'COMPLETE' ? '' : '. A scanner skips it until it is complete.'}</p>
          <Chart key={current.contract_id} list={list} contract={current.contract_id} side={side} />
        </>
      ) : null}
    </Panel>
  )
}
