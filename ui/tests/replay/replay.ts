// The provider of the browser tests (REQ-UI-057): it replays what was recorded from the Rust engine
// and holds no logic. It knows only "this line gives this answer and these messages". A call that
// was not recorded has no answer and is written down, so that the test shows it.
//
// A recording is one JSON file in `tests/fixtures`: `{"exchanges": [{"line", "answer", "events"}]}`,
// in the order made. `line` is the line the engine read; `events` are the messages it sent after it.

/** The values a page makes itself, which differ in every run. Everything else must be equal. */
const PAGE_MADE: readonly string[] = ['command_id', 'idempotency_key']
const TRANSPORT_CALLS: readonly string[] = ['subscribe', 'unsubscribe', 'resync']

interface Exchange {
  /** The bridge command of the line, as the page calls it. */
  readonly command: string
  /** What the page sends with it, as a comparable text. */
  readonly sent: string
  readonly isCommand: boolean
  readonly answer: unknown
  readonly events: readonly Message[]
}
interface Message { readonly topic: string; readonly kind?: unknown }
export type Recording = readonly Exchange[]

type Fields = Record<string, unknown>
const isObject = (value: unknown): value is Fields => typeof value === 'object' && value !== null && !Array.isArray(value)

/** JSON with the keys of every object in order, so that equal values have equal texts. */
const written = (value: unknown): string =>
  JSON.stringify(value, (_key, inner: unknown) => (isObject(inner) ? Object.fromEntries(Object.entries(inner).sort(([a], [b]) => (a < b ? -1 : 1))) : inner))

/** The keys of a command's body that a recording never holds: the recorder writes "not stored". */
const SECRETS: readonly string[] = ['password', 'password_again', 'recovery_code']

/** The keys stay, so that a command without one is not taken; only their values are passed over. */
const hidden = (value: unknown, keys: readonly string[], word: string): unknown =>
  isObject(value) ? Object.fromEntries(Object.entries(value).map(([key, inner]) => [key, keys.includes(key) ? word : inner])) : value

/** The same at any depth, for a secret that stands in a part of the body (`reauth.password`). */
const hiddenDeep = (value: unknown): unknown =>
  (isObject(value) ? Object.fromEntries(Object.entries(value).map(([key, inner]) => [key, SECRETS.includes(key) ? 'not stored' : hiddenDeep(inner)])) : value)
function masked(request: unknown): unknown {
  const outer = hidden(request, PAGE_MADE, 'made by the page')
  return isObject(outer) && isObject(outer.body) ? { ...outer, body: hiddenDeep(outer.body) } : outer
}

function refuse(why: string): never {
  throw new Error(`Not a recording: ${why}`)
}

function keys(value: unknown, expected: readonly string[], what: string): Fields {
  if (!isObject(value) || written(Object.keys(value).sort()) !== written([...expected].sort())) refuse(`${what} has not exactly the keys ${expected.join(', ')}`)
  return value
}

function exchange(value: unknown): Exchange {
  const { line, answer, events } = keys(value, ['line', 'answer', 'events'], 'an exchange')
  if (!isObject(line) || typeof line.op !== 'string') refuse('a line names no operation')
  if (!Array.isArray(events) || !events.every((e): e is Message => isObject(e) && typeof e.topic === 'string')) refuse('a message has no topic')
  const transport = TRANSPORT_CALLS.includes(line.op)
  if (!transport && !isObject(line.request)) refuse(`${line.op} has no request`)
  const request = transport ? line : line.request
  return {
    command: transport ? line.op : line.op.replace('.', '_'),
    sent: written(masked(request)),
    isCommand: isObject(request) && PAGE_MADE.every((key) => key in request),
    answer,
    events,
  }
}

/** Equal reads between the same two commands must say the same, or the page's count would choose. */
function checkStretches(recording: Recording): void {
  let said = new Map<string, string>()
  for (const one of recording) {
    if (one.isCommand) {
      said = new Map()
      continue
    }
    const call = `${one.command} ${one.sent}`
    const says = written([one.answer, one.events])
    if ((said.get(call) ?? says) !== says) refuse(`${call} is answered in two ways with no command between`)
    said.set(call, says)
  }
}

/** Checks the form of a recording file and reads it. */
export function readRecording(value: unknown): Recording {
  const { exchanges } = keys(value, ['exchanges'], 'the file')
  if (!Array.isArray(exchanges) || exchanges.length === 0) refuse('there are no exchanges')
  const recording = exchanges.map(exchange)
  checkStretches(recording)
  return recording
}

interface Reply { readonly answer: unknown; readonly events: readonly unknown[] }
interface Options {
  /** A fault of the transport, not of the engine: the change with this number, from 1, is lost. */
  readonly loseChange?: number
}

/**
 * Commands are answered in the recorded order, each once. A read or a transport call is answered
 * from the exchanges between the last answered command and the next, as often as it is asked.
 */
export function createReplay(recording: Recording, { loseChange }: Options = {}) {
  const misses: string[] = []
  let answered = 0 // commands
  let changes = 0
  const stretch = () => {
    let commands = 0
    return recording.filter((one) => !one.isCommand ? commands === answered : ((commands += 1), false))
  }
  const arrives = (message: unknown) => !(isObject(message) && message.kind === 'delta' && (changes += 1) === loseChange)

  return {
    misses,
    /** Null when there is no recorded answer. */
    call(command: string, request: unknown): Reply | null {
      const sent = written(masked(request))
      const commands = recording.filter((one) => one.isCommand)
      const isCommand = commands.some((one) => one.command === command)
      const next = isCommand ? commands[answered] : stretch().find((one) => one.command === command && one.sent === sent)
      if (next?.command !== command || next.sent !== sent) {
        misses.push(`${command} ${JSON.stringify(request)}`)
        return null
      }
      if (isCommand) answered += 1
      return { answer: next.answer, events: next.events.filter(arrives) }
    },
  }
}
