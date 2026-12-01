// Bars for the Manual page's charts, with the indicators drawn on them (11-market-data §5): Heikin-Ashi, EMAs, SMA 18 and Moxy.
// One indicator library serves charts, OSS, VOG and the engine (REQ-MD-009, L14), so the lines on screen are the ones the rules use.
// Stand-in for the Rust projector. VWAP uses the volume of the simulated feed. Moxy needs enough bars to warm up; until then it says so instead of drawing a guess.
import { parseContractId } from '@engine/contract/contractId'
import { TRADEABLE } from '@engine/fixtures/instruments'
import { ema, heikinAshi, hma, moxy, moxyState, sma, vwap, type Bar } from '@engine/indicators'
import { engine, real } from './adapter'
export const UNDERLYING_FRAMES = ['1m', '2m', '5m', '10m', '15m'] as const
export const CONTRACT_FRAMES = ['2m', '5m', '15m'] as const
const EMAS = [8, 21, 50, 100] as const
const finite = (v: number): number | null => (Number.isFinite(v) ? v : null)
const series = (values: number[]): (number | null)[] => values.map(finite)
const stamp = (t: number): string => new Date(real(t)).toISOString()
const candle = (b: Bar) => ({ t: stamp(b.t), o: b.o, h: b.h, l: b.l, c: b.c })
function moxyWire(bars: Bar[]) {
  const points = moxy(bars)
  const state = moxyState(points)
  return {
    points: points.map((p) => (Number.isFinite(p.mom) && Number.isFinite(p.signal) ? { mom: p.mom, signal: p.signal, hist: p.hist } : null)),
    state: state ? { mom: state.momBull ? 'BULL' : 'BEAR', accel: state.accelUp ? 'UP' : 'DOWN', zero: state.aboveZero ? 'ABOVE' : 'BELOW', mom_value: state.mom, hist_value: state.hist } : null,
  }
}
/** Frames this key supports, so a bad frame is refused instead of guessed. */
export const framesFor = (contract: string | null): readonly string[] => (contract ? CONTRACT_FRAMES : UNDERLYING_FRAMES)
export function manualBars(symbol: string, timeframe: string, contract: string | null) {
  const known = contract ? parseContractId(contract).symbol === symbol : TRADEABLE.some((i) => i.symbol === symbol)
  const frame = framesFor(contract).includes(timeframe) ? timeframe : (contract ? '2m' : '1m')
  const bars = known ? engine.barsView(contract ?? `U:${symbol}`, frame).bars : []
  const closes = bars.map((b) => b.c)
  const origin = (b: (typeof bars)[number]): Bar => ({ ...b, origin: b.origin })
  const raw = bars.map(origin)
  return {
    symbol, contract_id: contract, timeframe: frame, frames: framesFor(contract), known, bars: bars.map(candle), origins: bars.map((b) => b.origin),
    ha: heikinAshi(raw).map(candle), ema: Object.fromEntries(EMAS.map((n) => [String(n), series(ema(closes, n))])), sma18: series(sma(closes, 18)), moxy: moxyWire(raw),
    vwap: series(vwap(raw)), hma: { '21': series(hma(closes, 21)) }, volume_available: true, volume_note: 'Volume here is simulated, so VWAP is too. A real feed brings real volume.',
  }
}
