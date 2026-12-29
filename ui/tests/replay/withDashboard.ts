// TEST MESSAGES for the Dashboard, the page every sign-in lands on, which asks the engine itself
// since M1-76: the other recordings and the exchanges that tests write were made before it. Each
// stretch between two commands gets the lines it does not hold; `dashboard.json` holds its own.
import { message } from './withBar'
const USD = (amount: string) => ({ amount, currency: 'USD' })
/** The limit is the default of `risk.max_daily_loss_owner` (18). */
const LOSS = { loss: USD('0.00'), limit: USD('1000.00'), used_pct: '0.00', accounts: [] }
const NOTHING_TODAY = { net_pnl: USD('0.00'), open_positions: 0, protected_positions: 0, working_orders: 0 }
const TOPICS = ['risk', 'trades', 'studio']
const EVERY_TRADE = { day: null, book: null, side: null, strategy: null, scanner: null, result: null, before: null }
const LINES = [
  {
    line: { op: 'subscribe', topics: TOPICS },
    answer: null,
    events: [message('risk', { real: LOSS, dry_run: LOSS }), message('trades', { trades: [], more: false }), message('studio', { definitions: [] })],
  },
  { line: { op: 'unsubscribe', topics: TOPICS }, answer: null, events: [] },
  { line: { op: 'dashboard.summary', request: {} }, answer: { readiness: [{ item: 'ENGINE', missing: null }], today: { real: NOTHING_TODAY, dry_run: NOTHING_TODAY } }, events: [] },
  { line: { op: 'market.history_readiness', request: {} }, answer: { instruments: [] }, events: [] },
  { line: { op: 'trades.list', request: EVERY_TRADE }, answer: { trades: [], more: false }, events: [] },
  { line: { op: 'studio.definitions', request: { kind: null, state: null } }, answer: { definitions: [] }, events: [] },
]
interface Exchange { readonly line: { readonly request?: unknown } }
const isObject = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value)
/** JSON with the keys of every object in order, so that equal lines have equal texts. */
const written = (value: unknown): string =>
  JSON.stringify(value, (_key, inner: unknown) => (isObject(inner) ? Object.fromEntries(Object.entries(inner).sort(([a], [b]) => (a < b ? -1 : 1))) : inner))
const isCommand = ({ line }: Exchange): boolean => isObject(line.request) && 'command_id' in line.request
/** A command opens or closes the pages, so each stretch that follows one is given the Dashboard's lines. */
export function withDashboard(recording: { readonly exchanges: readonly Exchange[] }): { exchanges: readonly Exchange[] } {
  const stretches: Exchange[][] = [[]]
  for (const one of recording.exchanges) {
    if (isCommand(one)) stretches.push([one])
    else stretches[stretches.length - 1]?.push(one)
  }
  const missing = (stretch: readonly Exchange[]) => LINES.filter((test) => !stretch.some((one) => written(one.line) === written(test.line)))
  return { exchanges: stretches.flatMap((stretch) => [...stretch, ...missing(stretch)]) }
}
