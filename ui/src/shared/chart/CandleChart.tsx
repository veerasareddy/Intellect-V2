import { useState } from 'react'
import { useElementWidth } from '../useElementWidth'
import { barAt, candleShapes, gridLines, linePaths, markShapes, moxyShapes, scaleOf, timeTicks, type Mark } from './chartGeometry'
import { HullLine } from './HullLine'
import { MarksLayer } from './MarkLines'
import { clockIn, price, tickLabel, zoneAbbreviation } from './chartText'
import type { Indicators } from './indicators'
import { LINE_COLOURS } from './indicators'
import type { ChartBars } from './chartBars'
import styles from './CandleChart.module.css'
const PAD = 6
const AXIS = 52
const FOOT = 16
interface ChartProps { readonly bars: ChartBars; readonly currency: string; readonly zone: string; readonly on: Indicators; readonly height: number; readonly moxyHeight: number; /** Fills to draw on the bars: where the trade was bought and sold. */ readonly marks?: readonly Mark[]; /** Shade the bars that are stored vendor history, so live bars stand out. */ readonly shadeHistory?: boolean; /** A sentence that stands after the time zone under the chart. */ readonly note?: string | undefined }
function Readout({ bar, currency, zone }: { bar: { t: string; o: number; h: number; l: number; c: number }; currency: string; zone: string }) {
  return (
    <p className={styles.readout} aria-live="off">
      <time>{clockIn(bar.t, zone)}</time><span>O {price(bar.o, currency)}</span><span>H {price(bar.h, currency)}</span><span>L {price(bar.l, currency)}</span><span>C <strong data-up={bar.c >= bar.o}>{price(bar.c, currency)}</strong></span>
    </p>
  )
}
/** A faint column behind each bar that is stored vendor history, so the bars seen live stand out. */
function HistoryShade({ show, origins = [], keys, scale, top, height }: { show: boolean; origins?: readonly string[] | undefined; keys: readonly { t: string }[]; scale: { x: (i: number) => number; step: number }; top: number; height: number }) {
  if (!show) return null
  return <>{origins.map((o, i) => (o === 'vendor_hist' ? <rect key={keys[i]?.t ?? i} className={styles.history} x={scale.x(i) - scale.step / 2} y={top} width={scale.step} height={height} /> : null))}</>
}
/** The live price: a line across the chart and a tag on the axis. A trade study is not live, so it leaves this off and shows only the trade's own lines. */
function LastPrice({ show, y, up, left, plotWidth, text }: { show: boolean; y: number; up: boolean; left: number; plotWidth: number; text: string }) {
  if (!show) return null
  return (
    <>
      <line className={styles.lastLine} x1={left} x2={plotWidth} y1={y} y2={y} data-up={up} />
      <g data-up={up}><rect className={styles.tag} x={plotWidth + 2} y={y - 8} width={AXIS - 4} height={16} rx={2} /><text className={styles.tagText} x={plotWidth + AXIS / 2} y={y + 4}>{text}</text></g>
    </>
  )
}
/** The values of one drawn line: the SMA, the VWAP, or the EMA of that length. */
const lineValues = (bars: ChartBars, key: string): readonly (number | null)[] => (key === 'sma18' ? bars.sma18 : key === 'vwap' ? bars.vwap : (bars.ema[key.replace('ema', '')] ?? []))
function MoxyState({ state }: { state: ChartBars['moxy']['state'] }) {
  if (!state) return <span className={styles.warming}>Moxy is warming up: it needs more bars.</span>
  return (
    <span className={styles.chips}>
      <b data-tone={state.mom === 'BULL' ? 'good' : 'bad'}>MOM: {state.mom}</b><b data-tone={state.accel === 'UP' ? 'good' : 'bad'}>ACCEL: {state.accel}</b><b data-tone={state.zero === 'ABOVE' ? 'good' : 'bad'}>ZERO: {state.zero}</b>
      <i>{state.mom_value.toFixed(3)} · hist {state.hist_value.toFixed(3)}</i>
    </span>
  )
}
/**
 * Candles with the lines the owner switched on, a price axis, a time axis in the market's own zone, a live-price tag, a hover
 * readout, and the Moxy panel underneath on the same time axis. Drawn in real pixels, so text and lines stay sharp at any size.
 */
export function CandleChart({ bars, currency, zone, on, height, moxyHeight, marks = [], shadeHistory, note }: ChartProps) {
  const { ref, width } = useElementWidth<HTMLDivElement>(520)
  const [hover, setHover] = useState<number | null>(null)
  const shown = on.ha ? bars.ha : bars.bars
  const plotWidth = Math.max(100, width - AXIS)
  const scale = scaleOf(shown, plotWidth, height - FOOT, PAD)
  const first = shown[0], last = shown[shown.length - 1]
  const cursor = hover === null ? last : shown[hover]
  if (!scale || !first || !last || !cursor) return <p className={styles.empty}>No bars yet.</p>
  const moxy = on.moxy ? moxyShapes(bars.moxy.points, plotWidth, moxyHeight, PAD) : null
  const lines = [...Object.entries(LINE_COLOURS).flatMap(([key, colour]) => (on[key as keyof Indicators] ? [{ key, colour, values: lineValues(bars, key) }] : []))]
  const tag = scale.y(last.c)
  const placed = markShapes(shown, marks, scale)
  return (
    <div ref={ref} className={styles.chart}>
      <Readout bar={cursor} currency={currency} zone={zone} />
      <svg className={styles.svg} width={width} height={height} role="img" aria-label={`Candles, ${String(shown.length)} bars`}
        onMouseMove={(e) => { const r = e.currentTarget.getBoundingClientRect(); setHover(barAt(shown.length, e.clientX - r.left, plotWidth, PAD)) }} onMouseLeave={() => { setHover(null) }}>
        {gridLines(scale, 4, height - FOOT, PAD).map((g) => <g key={g.y}><line className={styles.grid} x1={PAD} x2={plotWidth} y1={g.y} y2={g.y} /><text className={styles.axis} x={plotWidth + 4} y={g.y + 3}>{g.value.toFixed(2)}</text></g>)}
        <HistoryShade show={shadeHistory === true} origins={bars.origins} keys={shown} scale={scale} top={PAD} height={height - FOOT - PAD * 2} />
        {hover === null ? null : <rect className={styles.hover} x={scale.x(hover) - scale.step / 2} y={PAD} width={scale.step} height={height - FOOT - PAD * 2} />}
        {candleShapes(shown, scale).map((c, i) => (
          <g key={shown[i]?.t ?? i} data-up={c.up}><line className={styles.wick} x1={c.x} x2={c.x} y1={c.wickTop} y2={c.wickBottom} /><rect className={styles.candle} x={c.x - c.width / 2} y={c.bodyTop} width={c.width} height={c.bodyHeight} /></g>
        ))}
        {lines.flatMap((l) => linePaths(l.values, scale).map((points, i) => <polyline key={`${l.key}:${String(i)}`} className={styles.line} data-line={l.key} points={points} stroke={l.colour} />))}
        <HullLine on={on.hma21} values={bars.hma['21']} scale={scale} />
        <MarksLayer shapes={placed} />
        <LastPrice show={marks.length === 0} y={tag} up={last.c >= last.o} left={PAD} plotWidth={plotWidth} text={last.c.toFixed(2)} />
        {timeTicks(shown.length, 4).map((i, k, all) => <text key={i} className={styles.axis} x={scale.x(i)} y={height - 3} textAnchor="middle">{tickLabel(shown[i]?.t ?? first.t, zone, k === 0 ? null : (shown[all[k - 1] ?? 0]?.t ?? null))}</text>)}
      </svg>
      <p className={styles.zone}>{[`Times in ${zone} (${zoneAbbreviation(zone, last.t)})`, note].filter(Boolean).join(' · ')}</p>
      {on.moxy ? (
        <div className={styles.moxy}>
          <MoxyState state={bars.moxy.state} />
          {moxy ? (
            <svg className={styles.svg} width={width} height={moxyHeight} role="img" aria-label="Moxy momentum">
              <line className={styles.zero} x1={PAD} x2={plotWidth} y1={moxy.zeroY} y2={moxy.zeroY} />
              {moxy.bars.map((b) => <rect key={b.x} className={styles.hist} data-up={b.up} x={b.x} y={b.y} width={b.width} height={b.height} />)}
              {moxy.mom.map((p) => <polyline key={`m${p}`} className={styles.line} points={p} stroke="#22d3ee" />)}
              {moxy.signal.map((p) => <polyline key={`s${p}`} className={styles.line} points={p} stroke="#facc15" />)}
            </svg>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}
