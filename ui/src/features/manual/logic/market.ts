// The engine's market answers as the upper half of the Manual page draws them. Nothing here works out
// a figure: texts become the numbers that a drawing needs, and words of the engine become words and tones.
import type { ChainOption, ChartBars as Answer, InstrumentReadiness, OptionChain, VixLevel } from '@/contract/types'
import type { ChartBars } from '@/shared/chart/chartBars'
import { written } from '@/shared/decimal'
import type { Right } from './ticket'

/** The instruments that can be traded (ADR-0023); the order of the tabs. */
export const TRADED: readonly string[] = ['SPX', 'SPY', 'QQQ']

const numbers = (line: readonly (string | null)[]): (number | null)[] => line.map((v) => (v === null ? null : Number(v)))
const candle = (t: string, b: { open: string; high: string; low: string; close: string }) => ({ t, o: Number(b.open), h: Number(b.high), l: Number(b.low), c: Number(b.close) })

function moxyOf({ moxy, moxy_state: state }: Answer): ChartBars['moxy'] {
  const points = moxy.map((p) => (p === null ? null : { mom: Number(p.momentum), signal: Number(p.signal), hist: Number(p.histogram) }))
  const last = points[points.length - 1]
  if (state === null || !last) return { points, state: null }
  return { points, state: { mom: state.momentum, accel: state.acceleration, zero: state.zero_line, mom_value: last.mom, hist_value: last.hist } }
}

export function chartOf(answer: Answer): ChartBars {
  const at = (i: number): string => answer.bars[i]?.start ?? ''
  return {
    bars: answer.bars.map((b) => candle(b.start, b)),
    ha: answer.heikin_ashi.map((b, i) => candle(at(i), b)),
    // The chart shades one kind: history and snapshots were both not seen live.
    origins: answer.origins.map((o) => (o === 'live' ? 'live' : 'vendor_hist')),
    ema: { '8': numbers(answer.ema_8), '21': numbers(answer.ema_21), '50': numbers(answer.ema_50), '100': numbers(answer.ema_100) },
    sma18: numbers(answer.sma_18),
    vwap: answer.vwap === null ? answer.bars.map(() => null) : numbers(answer.vwap),
    hma: { '21': numbers(answer.hma_21) },
    moxy: moxyOf(answer),
  }
}

/** A contract of the engine's chain, with the words the page calls it by. Nothing is read from its id. */
export interface Contract { readonly contractId: string; readonly label: string; readonly option: ChainOption }

export const sideName = (right: Right): string => (right === 'C' ? 'Call' : 'Put')

export function atStrike(chain: OptionChain | null, strike: number | null, right: Right): Contract | null {
  const row = chain?.strikes.find((s) => Number(s.strike) === strike)
  const option = right === 'C' ? row?.call : row?.put
  if (!chain || !row || !option) return null
  return { contractId: option.contract_id, label: `${chain.symbol} ${String(Number(row.strike))} ${sideName(right)}`, option }
}

/** While nobody knows whether the figures are invented, none is shown. */
const unsourced = (problem: string | null): string => (problem === null ? 'Reading where these figures come from…' : `${problem} Nobody can say where the figures come from, so none is shown.`)

interface ChainState { readonly data: OptionChain | null; readonly problem: string | null; readonly none: boolean }

/** Why there is no chain to show, in one sentence, or null when there is one. */
export function noChain(symbol: string, chain: ChainState, known: boolean, sourceProblem: string | null): { readonly text: string; readonly alert: boolean } | null {
  if (!known) return { text: unsourced(sourceProblem), alert: sourceProblem !== null }
  if (chain.none || chain.data?.strikes.length === 0) return { text: `No ${symbol} options that expire today are loaded, so there is no chain.`, alert: false }
  if (chain.data !== null) return null
  if (chain.problem === null) return { text: 'Reading the option chain…', alert: false }
  return { text: `The chain could not be loaded. ${chain.problem} The page tries again every few seconds.`, alert: true }
}

export const inTheMoney= (right: Right, strike: string, spot: string | null): boolean => spot !== null && (right === 'C' ? Number(strike) < Number(spot) : Number(strike) > Number(spot))

/** Ages are as of sending (19 §2): the time since the answer arrived is added. */
export const ageNow = (age: number | null, at: number, now: number): number | null => (age === null ? null : age + Math.max(0, now - at))

const SOURCES: Readonly<Record<NonNullable<InstrumentReadiness['source']>, string>> = { synthetic: 'invented sample data', tastytrade: 'tastytrade', ibkr: 'IBKR' }

export const sourceLine = (source: InstrumentReadiness['source']): string => `Source: ${source === null ? 'not known' : SOURCES[source]}.`

/** What the shading means, when some bar is shaded. */
export const shadedNote = (origins: Answer['origins']): string | undefined => (origins.every((o) => o === 'live') ? undefined : 'Shaded bars are stored history; the others were seen live.')

interface Ring { readonly fraction: number; readonly tone: 'good' | 'warn' | 'bad' | 'cool' | 'muted'; readonly centre: string; readonly caption: string; readonly title: string }
const BANDS: Readonly<Record<VixLevel['regime'], { readonly short: string; readonly words: string; readonly tone: Ring['tone'] }>> = {
  under_15: { short: 'VIX <15', words: 'under 15', tone: 'cool' },
  '15_to_20': { short: 'VIX 15–20', words: 'between 15 and 20', tone: 'good' },
  '20_to_25': { short: 'VIX 20–25', words: 'between 20 and 25', tone: 'warn' },
  from_25: { short: 'VIX 25+', words: '25 or more', tone: 'bad' },
}
/** A full ring is a VIX of 40, as the ring always was. */
const FULL = 40

export function vixRing(vix: VixLevel | null, quality: string | null): Ring {
  if (vix === null) return { fraction: 0, tone: 'muted', centre: '—', caption: 'VIX', title: 'No VIX reading' }
  const band = BANDS[vix.regime]
  const value = written(vix.value)
  const current = quality === null || quality === 'LIVE'
  return { fraction: Number(vix.value) / FULL, tone: current ? band.tone : 'muted', centre: value, caption: band.short, title: `VIX ${value}: ${band.words}${current ? '' : '. This price is not current.'}` }
}
