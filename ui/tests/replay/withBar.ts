// TEST MESSAGES for the top bar, which reads the topics `mode`, `safety`, `positions`, `system` and `alerts`
// on every page: the recordings were made before it. A recording that names one says it itself.

export const PAPER = { environment: 'paper', dry_run: { paper: true, live: true }, manual_route: { paper: 'SIM', live: 'SIM' }, kill_switch: false, automated_book: 'DRY' }
export const NORMAL = { state: 'NORMAL', blocks: [], halt: null }

/** A book with so many positions and working orders and no figure known. */
export const book = (positions = 0, working_orders = 0) =>
  ({ positions, working_orders, contracts: 0, covered: 0, cost: null, value: null, net_pnl: null, if_targets_fill: null, max_loss: null, reward_to_risk: null })
const EMPTY_BOOK = book()
export const NOTHING_OPEN = { positions: [], totals: { real: EMPTY_BOOK, dry_run: EMPTY_BOOK }, unassigned: [] }
export const RUNNING = { platform_mode: 'READY', stop: null }

export const message = (topic: string, data: object, seq = 0, kind = 'snapshot') => ({ v: 1, topic, kind, seq, ts_ns: 1, data })

export const followed = (topic: string, data: object) => [
  { line: { op: 'subscribe', topics: [topic] }, answer: null, events: [message(topic, data)] },
  { line: { op: 'unsubscribe', topics: [topic] }, answer: null, events: [] },
]

interface Line { readonly op?: unknown; readonly topics?: unknown; readonly request?: unknown }
interface Exchange { readonly line: Line }

const names = (exchanges: readonly Exchange[], topic: string): boolean =>
  exchanges.some((one) => Array.isArray(one.line.topics) && one.line.topics.includes(topic))

const isCommand = ({ line }: Exchange): boolean =>
  typeof line.request === 'object' && line.request !== null && 'command_id' in line.request

/** A command opens or closes the pages, so the lines of the bar stand at the start and behind each one. */
export function withBar(recording: { readonly exchanges: readonly Exchange[] }): object {
  const { exchanges } = recording
  const bar = [['mode', PAPER], ['safety', NORMAL], ['positions', NOTHING_OPEN], ['system', RUNNING], ['alerts', { alerts: [] }]] as const
  // The Positions page also follows the working orders and asks which broker is connected.
  const venues = { line: { op: 'venues.list', request: {} }, answer: { venues: [] }, events: [] }
  const lines = [
    ...[...bar, ['orders', { orders: [] }] as const].flatMap(([topic, data]) => (names(exchanges, topic) ? [] : followed(topic, data))),
    ...(exchanges.some((one) => one.line.op === 'venues.list') ? [] : [venues]),
  ]
  return { exchanges: [...lines, ...exchanges.flatMap((one) => (isCommand(one) ? [one, ...lines] : [one]))] }
}
