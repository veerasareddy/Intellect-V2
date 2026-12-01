// The strikes of one instrument for a chart picker: each contract with its side, its strike and the state of its stored history. One read, no bars: the chart asks for the bars of the one contract chosen.
// Stand-in for the Rust projector (11 §6, REQ-MD-018).
import { TRADEABLE } from '@engine/fixtures/instruments'
import { historyOfOption, rulesFor } from '@engine/optionHistory'
import { engine, vogMinBars } from './adapter'
export function strikesWire(symbol: string) {
  const u = engine.market.underlying(symbol)
  const inst = TRADEABLE.find((i) => i.symbol === symbol)
  if (!u || !inst) return null
  const rules = rulesFor(vogMinBars(), 10)
  const strikes = [...u.opts.values()].sort((a, b) => a.strike - b.strike || a.right.localeCompare(b.right)).map((o) => {
    const h = historyOfOption(o, engine.market.now, rules)
    return { contract_id: o.contract, strike: o.strike, side: o.right === 'C' ? 'CALL' : 'PUT', state: h.state, bars: h.bars }
  })
  return { symbol, currency: inst.currency, zone: inst.exchangeTz, atm: u.atm, min_bars: rules.minBars, instruments: TRADEABLE.map((i) => i.symbol), strikes }
}
