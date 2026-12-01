// Plain-words text for each pre-flight check (05 §5 reason-code registry, stand-in). The engine returns names and values;
// this is what the owner reads: a short title for the check's result and one sentence saying why.
import type { Check } from '@engine/preflight'
interface Text { readonly label: string; readonly detail: string }
type Values = Record<string, unknown>
const s = (v: unknown): string => (typeof v === 'string' || typeof v === 'number' ? String(v) : '—')
const money = (v: unknown): string => `$${Number(v).toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
type Writer = (values: Values) => { readonly PASS: Text; readonly WARN?: Text; readonly FAIL: Text }
const WRITERS: Readonly<Record<string, Writer>> = {
  venue_ready: (v) => ({ PASS: { label: 'Broker ready', detail: 'The broker session is connected and accepting orders.' }, FAIL: { label: 'Broker not ready', detail: `The broker session is ${s(v.state)}. Nothing can be sent.` } }),
  kill_switch: () => ({ PASS: { label: 'Kill switch off', detail: 'New entries are allowed.' }, FAIL: { label: 'Kill switch is on', detail: 'New entries are blocked until the kill switch is switched off.' } }),
  feed_fresh: (v) => ({ PASS: { label: 'Quotes live', detail: 'The price feed for this instrument is live.' }, WARN: { label: 'Quotes recovering', detail: `The feed is ${s(v.quality)}: prices may lag.` }, FAIL: { label: 'Quotes stale', detail: 'The price feed is not live, so the price you see may be old.' } }),
  quote_present: () => ({ PASS: { label: 'Two-sided quote', detail: 'The contract has a bid and an ask.' }, FAIL: { label: 'No two-sided quote', detail: 'The contract has no bid or no ask right now.' } }),
  tick_grid: (v) => ({ PASS: { label: 'On the tick grid', detail: 'The price is a price the market allows.' }, WARN: { label: 'Price moved to the tick grid', detail: `The order will rest at ${s(v.snapped)}, the nearest allowed price (ticks of ${s(v.tick)}).` }, FAIL: { label: 'Price off the tick grid', detail: 'The price is not one the market allows.' } }),
  fat_finger: (v) => ({ PASS: { label: 'Price near the market', detail: 'The limit is within the allowed distance of the mid.' }, FAIL: { label: 'Price too far from the market', detail: `${money(v.limit)} is more than ${s(v.band_pct)}% from the mid ${money(v.mid)}.` } }),
  quantity: (v) => ({
    PASS: { label: 'Quantity valid', detail: `${s(v.qty)} ${Number(v.qty) === 1 ? 'contract' : 'contracts'}.` },
    FAIL: v.mode === 'AUTO' ? { label: 'Capital does not cover one contract', detail: `One contract costs ${money(v.one_contract)}. Raise the capital or choose a cheaper strike.` } : { label: 'Quantity not valid', detail: 'The quantity must be a whole number of at least 1.' },
  }),
  max_qty: (v) => ({ PASS: { label: 'Within the maximum quantity', detail: `${s(v.qty)} of at most ${s(v.max)}.` }, FAIL: { label: 'Quantity above the maximum', detail: `${s(v.qty)} is more than the ${s(v.max)} allowed per order.` } }),
  capital: (v) => ({
    PASS: { label: 'Within your capital', detail: `${money(v.cost)} of ${money(v.capital)}.` }, WARN: { label: 'Quantity capped', detail: `Your capital would buy more than the maximum, so the quantity is capped. Cost ${money(v.cost)}.` },
    FAIL: { label: 'Cost is above your capital', detail: `${money(v.cost)} is more than the ${money(v.capital)} set for this ticket.` },
  }),
  buying_power: (v) => ({ PASS: { label: 'Within buying power', detail: 'The account can fund this order.' }, FAIL: { label: 'Not enough buying power', detail: `${money(v.cost)} is more than the ${money(v.buying_power)} the broker offers.` } }),
  entry_limits: (v) => ({ PASS: { label: 'Within your limits', detail: 'No switch or daily limit stops this entry.' }, FAIL: { label: 'A limit of yours stops this entry', detail: s(v.reason) } }),
  max_positions: (v) => ({ PASS: { label: 'Open positions below the limit', detail: `${s(v.open)} open of at most ${s(v.max)}.` }, FAIL: { label: 'Too many open positions', detail: `${s(v.open)} are open and the limit is ${s(v.max)}.` } }),
}
export function checkWire(c: Check) {
  const writer = WRITERS[c.name]
  const text = writer ? (writer(c.values)[c.result] ?? writer(c.values).PASS) : { label: c.name, detail: '' }
  return { name: c.name, result: c.result, label: text.label, detail: text.detail }
}
