// The expected move and the Moxy of the old sample data, which the strip of Trade Story (`context.ts`) still reads. The Options
// page asks the Rust engine since M1-73 and reads nothing from here.
import { TRADEABLE } from '@engine/fixtures/instruments'
import { intelFor } from '@engine/intel'
import { engine, expiryToday, iso, vogMinBars } from './adapter'
/** The instruments the owner watches, in the order of the instrument tabs elsewhere. */
const watched = (): string[] => TRADEABLE.map((i) => i.symbol).filter((s) => engine.config.bool(`instrument.${s}.enabled`))
/** One instrument's intelligence: the one asked for, else the focus; nothing when it is not watched or has no option chain. */
const shift = (t: string): string => iso(Date.parse(t))
type Side = NonNullable<NonNullable<ReturnType<typeof intelFor>>['moxy']>['calls']
const shifted = (side: Side): Side => ({ ...side, points: side.points.map((p) => ({ ...p, t: shift(p.t) })) })
/** One instrument's intelligence: the one asked for, else the focus; nothing when it is not watched or has no option chain. Its times are moved onto the real clock like every other time on screen. */
export function intelWire(symbol: string | null) {
  const sym = (symbol ?? engine.focus).toUpperCase()
  const list = watched()
  const wire = list.includes(sym) ? intelFor(engine.market, sym, { instruments: list, minBars: vogMinBars() }) : null
  if (wire === null) return null
  return { ...wire, generated_at: shift(wire.generated_at), expiry: expiryToday(false), moxy: wire.moxy === null ? null : { ...wire.moxy, calls: shifted(wire.moxy.calls), puts: shifted(wire.moxy.puts) } }
}
