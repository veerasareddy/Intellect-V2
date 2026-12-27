import { useMemo, useState } from 'react'
import type { BarsRequest, ChartBars, HistoryReadiness, InstrumentReadiness, StrikeHistory, Strikes } from '@/contract/types'
import { CandleChart } from '@/shared/chart/CandleChart'
import { ChartToolbar } from '@/shared/chart/ChartToolbar'
import { chartOf } from '@/shared/chart/engineBars'
import { DEFAULT_INDICATORS, type Indicators } from '@/shared/chart/indicators'
import { NeedsApp } from '@/shared/NeedsApp'
import { Panel } from '@/shared/Panel'
import { Segmented } from '@/shared/Segmented'
import { useShell } from '@/shared/shell'
import { Waiting } from '../parts/Waiting'
import { onSide, optionLabel, starting, stateText, type Side } from './logic/strikes'
import { BARS_MS, STRIKES_MS, useSources, useStrikeBars, useStrikeEngines, useStrikes, type StrikeEngines } from './useStrikes'
import styles from './StrikeChartTab.module.css'

const SIDES = [{ key: 'CALL', label: 'Call' }, { key: 'PUT', label: 'Put' }] as const
const FRAMES: readonly BarsRequest['tf'][] = ['2m', '5m', '15m']
const STARTING: Indicators = { ...DEFAULT_INDICATORS, ema8: true, ema21: true, ema50: true, sma18: true }
type Source = InstrumentReadiness['source']
const SOURCES: Readonly<Record<NonNullable<Source>, string>> = { synthetic: 'invented sample data', tastytrade: 'tastytrade', ibkr: 'IBKR' }

function Counts({ origins, side }: { readonly origins: ChartBars['origins']; readonly side: Side }) {
  const live = origins.filter((o) => o === 'live').length
  return <p className={styles.counts} aria-label="Where the bars came from">Showing the latest {origins.length} bars · {origins.length - live} stored history (shaded) · {live} seen live · {side === 'CALL' ? 'the call' : 'the put'} itself, not the index</p>
}

interface ChartProps { readonly engines: StrikeEngines; readonly list: Strikes; readonly contract: string; readonly side: Side }

/** The chosen option's own bars, with the engine's Heikin-Ashi, averages and Moxy. */
function Chart({ engines, list, contract, side }: ChartProps) {
  const [frame, setFrame] = useState<BarsRequest['tf']>('2m')
  const [on, setOn] = useState<Indicators>(STARTING)
  const asked = useStrikeBars(engines.market, contract, frame)
  const { data } = asked
  const bars = useMemo(() => (data === null ? null : chartOf(data)), [data])
  return (
    <>
      <ChartToolbar frames={FRAMES} frame={frame} on={on} onFrame={(f) => { const next = FRAMES.find((it) => it === f); if (next) setFrame(next) }}
        onToggle={(key) => { setOn((o) => ({ ...o, [key]: !o[key] })) }} volumeNote={data?.vwap === null ? 'No traded volume, so there is no VWAP.' : undefined} />
      <Waiting asked={asked} everyMs={BARS_MS} what="The chart" />
      {data !== null && data.bars.length === 0 ? <p className={styles.note} role="status">There are no bars of this option yet.</p> : null}
      {bars === null || data === null || data.bars.length === 0 ? null : (
        <>
          <CandleChart bars={bars} currency={list.currency} zone={list.zone} on={on} height={430} moxyHeight={150} shadeHistory />
          <Counts origins={data.origins} side={side} />
        </>
      )}
    </>
  )
}

/** A strike chosen from a decision arrives in the address; an empty one means none was chosen. */
const wanted = (id: string | null): string | null => (id === null || id === '' ? null : id)

interface PickerProps { readonly list: Strikes; readonly side: Side; readonly current: string; readonly onSymbol: (s: string) => void; readonly onSide: (s: Side) => void; readonly onStrike: (id: string) => void }
function Picker({ list, side, current, onSymbol, onSide: pickSide, onStrike }: PickerProps) {
  return (
    <div className={styles.controls}>
      <Segmented label="Instrument" options={list.instruments.map((i) => ({ key: i, label: i }))} value={list.symbol} onChange={onSymbol} />
      <Segmented label="Side" options={SIDES} value={side} onChange={pickSide} />
      <label>Strike <select value={current} onChange={(e) => { onStrike(e.target.value) }}>{onSide(list, side).map((s) => <option key={s.contract_id} value={s.contract_id}>{optionLabel(s, list.atm_strike)}</option>)}</select></label>
    </div>
  )
}

function State({ strike }: { readonly strike: StrikeHistory }) {
  const complete = strike.state === 'COMPLETE'
  return <p className={styles.state} data-complete={complete}>{stateText(strike.state)} · {strike.bars} two-minute bars stored{complete ? '' : '. A scanner skips it until it is complete.'}</p>
}

/** Said under the pickers, which stay, when there is nothing for the choice made. */
function Nothing({ symbol, any, side }: { readonly symbol: string; readonly any: boolean; readonly side: Side }) {
  const what = any ? `${symbol} ${side === 'CALL' ? 'call' : 'put'}` : symbol
  return <p className={styles.note} role="status">No {what} options are loaded, so there is no chart.</p>
}

/** Where the figures come from, once that is known. */
function Note({ source }: { readonly source: Source }) {
  if (source === null) return null
  const synthetic = source === 'synthetic'
  return <span className={synthetic ? styles.simulated : styles.note}>{synthetic ? 'SIMULATED DATA' : `Source: ${SOURCES[source]}`}</span>
}

const chosen = (list: Strikes, side: Side, picked: string | null): StrikeHistory | null =>
  onSide(list, side).find((s) => s.contract_id === picked) ?? starting(list, side)

const sourceOf = (sources: HistoryReadiness | null, symbol: string): Source => sources?.instruments.find((i) => i.symbol === symbol)?.source ?? null

function Chooser({ engines }: { readonly engines: StrikeEngines }) {
  const { params } = useShell()
  const [symbol, setSymbol] = useState(params.get('symbol') ?? 'SPX')
  const [side, setSide] = useState<Side>(params.get('side') === 'PUT' ? 'PUT' : 'CALL')
  const [picked, setPicked] = useState<string | null>(wanted(params.get('contract')))
  const asked = useStrikes(engines.strikes, symbol)
  const sources = useSources(engines.market)
  const list = asked.data
  const current = list === null ? null : chosen(list, side, picked)
  return (
    <Panel title="Strike chart" headerRight={<Note source={sourceOf(sources.data, symbol)} />}>
      <Waiting asked={asked} everyMs={STRIKES_MS} what="The strikes" />
      {sources.data === null ? <Waiting asked={sources} everyMs={STRIKES_MS} what="The source of the figures" /> : null}
      {list === null || sources.data === null ? null : (
        <>
          <Picker list={list} side={side} current={current?.contract_id ?? ''} onSymbol={(s) => { setSymbol(s); setPicked(null) }} onSide={(s) => { setSide(s); setPicked(null) }} onStrike={setPicked} />
          {current === null ? <Nothing symbol={symbol} any={list.strikes.length > 0} side={side} /> : (
            <>
              <State strike={current} />
              <Chart key={current.contract_id} engines={engines} list={list} contract={current.contract_id} side={side} />
            </>
          )}
        </>
      )}
    </Panel>
  )
}

/** Any strike of any instrument, call or put, as its own chart, so a decision in the log can be looked at on the chart behind it. */
export function StrikeChartTab() {
  const engines = useStrikeEngines()
  return engines === null ? <NeedsApp title="Strike chart" /> : <Chooser engines={engines} />
}
