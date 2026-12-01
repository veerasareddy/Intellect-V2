// The market around one instrument, in one small read, for the strip above the decisions: the VIX and its regime, how far the instrument is expected to move today, what Moxy
// says for calls and for puts, and how many option strikes have the history a scanner needs. Stand-in for the Rust projector; each part is the engine's own figure.
import { iso, optionReadiness } from './adapter'
import { intelWire } from './intel'
import { vixWire } from './manualRules'
const MICRO = 1e6
export function contextWire(symbol: string) {
  const intel = intelWire(symbol)
  if (intel === null) return null
  const vix = vixWire()
  const ready = optionReadiness(intel.symbol)
  const side = (s: { mom: string; accel: string; zero: string } | undefined) => (s === undefined ? null : { mom: s.mom, accel: s.accel, zero: s.zero })
  return {
    symbol: intel.symbol, instruments: intel.instruments,
    vix: vix === null ? null : { value: vix.value, tier: vix.tier, label: vix.label },
    move: { amount: intel.move.amount / MICRO, low: intel.move.low / MICRO, high: intel.move.high / MICRO },
    moxy: intel.moxy === null ? null : { calls: side(intel.moxy.calls), puts: side(intel.moxy.puts) },
    options: { ready: ready.strikes_ready, total: ready.strikes_total },
    at: iso(),
  }
}
