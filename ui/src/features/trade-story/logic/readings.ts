// The indicator readings behind a decision, in one short line each, read from what the engine recorded at the signal. A reading the engine did not have (a strike with too few bars
// has none) is "—", never zero.
import type { Decision } from '@/data/decisions'
const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null)
const flag = (v: unknown): boolean | null => (typeof v === 'boolean' ? v : null)
interface Readings { readonly bars: number | null; readonly ema: string; readonly moxy: string; readonly ha: string }
const ARROW = (up: boolean | null, upText: string, downText: string): string => (up === null ? '—' : up ? upText : downText)
/** Bars the strike had, the EMA 8 / 21 / 50, Moxy momentum, acceleration and zero line as arrows, and the Heikin-Ashi count. */
export function readings(d: Pick<Decision, 'indicators'>): Readings {
  const i = d.indicators
  const e = [num(i.ema8), num(i.ema21), num(i.ema50)].flatMap((x) => (x === null ? [] : [x]))
  const mom = flag(i.momBull), accel = flag(i.accelUp), zero = flag(i.aboveZero)
  const hasMoxy = mom !== null && accel !== null && zero !== null
  return {
    bars: num(i.bars),
    ema: e.length === 3 ? e.map((x) => x.toFixed(2)).join(' / ') : '—',
    moxy: hasMoxy ? `M${ARROW(mom, '↑', '↓')} A${ARROW(accel, '↑', '↓')} Z${ARROW(zero, '+', '−')}` : '—',
    ha: typeof i.ha === 'string' && i.ha !== '' ? i.ha : '—',
  }
}
