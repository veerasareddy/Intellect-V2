// TEST MESSAGES for the top bar, which reads the topics `mode`, `safety` and `positions` on every
// page: the recordings were made before it. A recording that names one of them says it itself.

export const PAPER = { environment: 'paper', dry_run: { paper: true, live: true }, manual_route: { paper: 'SIM', live: 'SIM' }, kill_switch: false }
export const NORMAL = { state: 'NORMAL', blocks: [], halt: null }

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
  const bar = [['mode', PAPER], ['safety', NORMAL], ['positions', { positions: [] }]] as const
  const lines = bar.flatMap(([topic, data]) => (names(exchanges, topic) ? [] : followed(topic, data)))
  return { exchanges: [...lines, ...exchanges.flatMap((one) => (isCommand(one) ? [one, ...lines] : [one]))] }
}
