// TEST MESSAGES for the tests that write their own exchanges: once the pages are open, the banner
// asks which day is played, on every page. None is loaded here.
const none = { v: 1, topic: 'player', kind: 'snapshot', seq: 0, ts_ns: 1, data: { loaded: null } }
const PAGES_OPEN = [
  { line: { op: 'subscribe', topics: ['player'] }, answer: null, events: [none] },
  { line: { op: 'unsubscribe', topics: ['player'] }, answer: null, events: [] },
]

const isCommand = (line: object): boolean =>
  'request' in line && typeof line.request === 'object' && line.request !== null && 'command_id' in line.request

/** A command opens or closes the pages, so the lines of the banner stand behind each one. */
export const withPages = (exchanges: readonly { readonly line: object }[]): object[] =>
  exchanges.flatMap((one) => (isCommand(one.line) ? [one, ...PAGES_OPEN] : [one]))
