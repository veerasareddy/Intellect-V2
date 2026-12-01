// Plain-words text for each spread pre-flight check (05 §5 reason-code registry, stand-in). The engine returns names and values;
// this is what the owner reads. Checks a single-leg order shares (broker, kill switch, feed, maximum quantity) use the Manual text.
import type { Check } from '@engine/preflight'
import { checkWire } from './manualChecks'
interface Text { readonly label: string; readonly detail: string }
type Values = Record<string, unknown>
type Writer = (values: Values) => { readonly PASS: Text; readonly WARN?: Text; readonly FAIL: Text }
const s = (v: unknown): string => (typeof v === 'string' || typeof v === 'number' ? String(v) : '—')
const money = (v: unknown): string => `$${Number(v).toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
function quantityFail(v: Values): Text {
  if (v.mode === 'AMOUNT') return { label: 'Your amount does not cover one spread', detail: `One spread can lose ${money(v.loss_per_unit)} and you chose ${money(v.budget)}. Raise the amount, or choose a narrower width.` }
  if (v.mode === 'AUTO') return { label: 'The wealth plan does not cover one spread', detail: `One spread can lose ${money(v.loss_per_unit)}, more than the plan allows. Choose a narrower width, or set your own amount.` }
  return { label: 'Quantity not valid', detail: 'The quantity must be a whole number of at least 1.' }
}
const WRITERS: Readonly<Record<string, Writer>> = {
  combo_supported: (v) => ({
    PASS: { label: 'Sent as one combo order', detail: 'The broker takes all legs in one order, so the legs fill together or not at all.' },
    FAIL: { label: 'This broker cannot take a combo order', detail: `Its session is ${s(v.venue_state)} and it has no native combo. Intellect never sends the legs one by one. Choose another broker.` },
  }),
  quotes_present: (v) => ({
    PASS: { label: 'Every leg quoted', detail: 'Each leg has a bid and an ask.' },
    FAIL: { label: 'A leg has no two-sided quote', detail: `${s(v.quoted)} of ${s(v.legs)} legs are quoted. Choose other strikes.` },
  }),
  price: (v) => ({
    PASS: { label: 'Net price valid', detail: `${money(v.net)} for a spread ${money(v.width)} wide.` },
    FAIL: { label: 'Net price not valid', detail: v.credit === true ? `A credit must be above zero and no more than the ${money(v.width)} width. This one is ${money(v.net)}.` : `A debit must be above zero and below the width. This one is ${money(v.net)}.` },
  }),
  quantity: (v) => ({
    PASS: { label: 'Quantity valid', detail: `${s(v.qty)} ${Number(v.qty) === 1 ? 'spread' : 'spreads'}.` },
    FAIL: quantityFail(v),
  }),
  wealth_plan: () => ({ PASS: { label: 'Wealth plan found', detail: 'The quantity is sized from this plan.' }, FAIL: { label: 'Wealth plan not found', detail: 'The chosen wealth plan does not exist. Choose another.' } }),
  plan_capital: (v) => ({
    PASS: { label: 'Within the plan capital', detail: `The most this can lose is ${money(v.max_loss)}.` },
    WARN: { label: 'More than the plan allows', detail: `The most this can lose is ${money(v.max_loss)}, above the ${money(v.plan_capital)} the plan sets for one trade. You typed the quantity, so it is allowed.` },
    FAIL: { label: 'More than the plan allows', detail: `The most this can lose is ${money(v.max_loss)}.` },
  }),
  entry_limits: (v) => ({ PASS: { label: 'Within your limits', detail: 'No switch or daily limit stops this entry.' }, FAIL: { label: 'A limit of yours stops this entry', detail: s(v.reason) } }),
  buying_power: (v) => ({
    PASS: { label: 'Within buying power', detail: 'The account can fund the most this spread can lose.' },
    FAIL: { label: 'Not enough buying power', detail: `The most this can lose, ${money(v.max_loss)}, is more than the ${money(v.buying_power)} the broker offers.` },
  }),
}
export function spreadCheckWire(c: Check) {
  const writer = WRITERS[c.name]
  if (!writer) return checkWire(c)
  const text = writer(c.values)
  const picked = text[c.result] ?? text.PASS
  return { name: c.name, result: c.result, label: picked.label, detail: picked.detail }
}
