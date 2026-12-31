// What the page holds of the Studio: the rows as the engine last gave them, and the commands that
// wait. A row changes only by a read or a snapshot of the engine, never by a press.
import type { Answer, TopicEvent } from '@/data/bridge'
import type { StudioEngine } from '@/data/studioEngine'
import type { DefinitionRow, Definitions, StudioChange } from '@/contract/types'
import { isFinishing } from './view'

/** How long a command may wait for the engine's word before the page says that none came. */
export const WAIT_MS = 30_000
/** How often a shown page reads the list while a strategy finishes trades: the topic tells none (M1-57). */
export const READ_AGAIN_MS = 30_000

export const NO_ANSWER = 'Intellect gave no answer that this page can read.'
export const NOT_CONFIRMED = 'Intellect has not confirmed this. Look at the list before you try it again.'
export const LINK_LOST = 'The connection was lost while this waited. The list shows what Intellect holds now.'
/** The key under which a new definition waits: it has no id yet. */
export const NEW = 'new'

export interface Result { readonly ok: boolean; readonly text: string }

export interface StudioState {
  /** Null while the engine has given none. */
  readonly rows: readonly DefinitionRow[] | null
  /** Why the topic is out of step, so that the rows may be old. */
  readonly lost: string | null
  /** Why the last read of the list gave no rows. */
  readonly unread: string | null
  /** The ids whose command waits for the engine. */
  readonly busy: ReadonlySet<string>
  /** What became of the last press on each, until the next press there or until it is closed. */
  readonly results: ReadonlyMap<string, Result>
}

/** The state that the topic tells when a command is done. */
type Done = 'PAUSED' | 'ACTIVE' | 'RENAMED' | 'ARCHIVED' | 'DRAFT' | 'VALIDATED' | 'APPLIED'

interface Command {
  /** The definition it is for, or `NEW`. */
  readonly key: string
  readonly send: () => Promise<Answer<unknown>>
  /** Null where the answer alone says that it is done. */
  readonly until: Done | null
  /** What is said when it is done. */
  readonly said: string
  /** Whether a row already is what was asked for, where a row can show that. */
  readonly shows?: (row: DefinitionRow) => boolean
}

/** `data` is the answer, or the message of the topic that said it was done; `change` the one that refused it. */
type Outcome = { readonly ok: true; readonly data: unknown } | { readonly ok: false; readonly text: string; readonly change?: StudioChange }

interface Waiting {
  readonly command: Command
  accepted: boolean
  data: unknown
  /** What the topic said of it; it can be faster than the answer. */
  heard: { readonly ok: boolean; readonly text: string; readonly change: StudioChange } | null
  /** What it came to, once that is known; nothing replaces it. */
  known: Outcome | null
  readonly end: (outcome: Outcome) => void
}

const refusedByTopic = (reason: string): string => `Intellect refused this. Nothing was changed. (${reason})`
const why = (failure: Exclude<Answer<never>, { readonly kind: 'answer' }>): string =>
  (failure.kind === 'refused' ? failure.refusal.message : NO_ANSWER)

function cell() {
  let state: StudioState = { rows: null, lost: null, unread: null, busy: new Set(), results: new Map() }
  const readers = new Set<() => void>()
  return {
    get: (): StudioState => state,
    set: (next: Partial<StudioState>): void => {
      state = { ...state, ...next }
      readers.forEach((told) => { told() })
    },
    subscribe: (told: () => void): (() => void) => {
      readers.add(told)
      return () => { readers.delete(told) }
    },
  }
}
type Cell = ReturnType<typeof cell>

/** The results with this one put in, or taken out. */
function withResult(all: ReadonlyMap<string, Result>, key: string, result: Result | null): ReadonlyMap<string, Result> {
  const next = new Map(all)
  if (result === null) next.delete(key)
  else next.set(key, result)
  return next
}

/** Reads the list. Only the last read counts, and each caller waits for that one. */
function reader(engine: StudioEngine, store: Cell) {
  let reads = 0
  let latest: Promise<void> = Promise.resolve()
  const read = (): Promise<void> => {
    const mine = ++reads
    latest = engine.list().then((answer) => {
      if (mine !== reads) return latest
      // A read says nothing about the topic: only a snapshot brings that back into step.
      if (answer.kind === 'answer') store.set({ rows: answer.data.definitions, unread: null })
      else store.set({ unread: why(answer) })
      return undefined
    })
    return latest
  }
  /** A snapshot is newer than any read on its way. */
  const overtake = (): void => { reads += 1; latest = Promise.resolve() }
  return { read, overtake }
}

/** One command for each definition at a time, each until the engine's word or the limit. */
function commands(store: Cell, read: () => Promise<void>) {
  const waiting = new Map<string, Waiting>()
  const marked = () => new Set(waiting.keys())

  const deliver = (one: Waiting): void => {
    const { key, said } = one.command
    const outcome = one.known
    if (waiting.get(key) !== one || outcome === null) return
    waiting.delete(key)
    const result = outcome.ok ? { ok: true, text: said } : { ok: false, text: outcome.text }
    store.set({ busy: marked(), results: withResult(store.get().results, key, result) })
    one.end(outcome)
  }
  /** The row is read again before the next press is taken. */
  const finish = (one: Waiting, outcome: Outcome): void => {
    if (waiting.get(one.command.key) !== one || one.known !== null) return
    one.known = outcome
    void read().then(() => { deliver(one) })
  }
  const settle = (one: Waiting): void => {
    if (!one.accepted) return
    if (one.command.until === null) finish(one, { ok: true, data: one.data })
    else if (one.heard !== null) finish(one, one.heard.ok ? { ok: true, data: one.heard.change } : { ok: false, text: one.heard.text, change: one.heard.change })
  }
  /** Ends the wait now: with what is known already, else with this. */
  const give = (one: Waiting, outcome: Outcome): void => {
    one.known ??= outcome
    deliver(one)
  }

  const answered = (one: Waiting, answer: Answer<unknown>): void => {
    // A late answer changes nothing that was said, but the list may have changed with it.
    if (waiting.get(one.command.key) !== one) { void read(); return }
    if (answer.kind !== 'answer') { finish(one, { ok: false, text: why(answer) }); return }
    one.accepted = true
    one.data = answer.data
    settle(one)
  }
  const run = (command: Command): Promise<Outcome | null> => {
    if (waiting.has(command.key)) return Promise.resolve(null)
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        if (waiting.get(command.key) !== one) return
        give(one, { ok: false, text: NOT_CONFIRMED })
        void read()
      }, WAIT_MS)
      const one: Waiting = { command, accepted: false, data: null, heard: null, known: null, end: (outcome) => { clearTimeout(timer); resolve(outcome) } }
      waiting.set(command.key, one)
      store.set({ busy: marked(), results: withResult(store.get().results, command.key, null) })
      void command.send().then((answer) => { answered(one, answer) })
    })
  }
  const heard = (change: StudioChange): void => {
    const one = waiting.get(change.id)
    if (one === undefined) return
    if (change.state === one.command.until) one.heard = { ok: true, text: '', change }
    else if (change.state === 'REJECTED') one.heard = { ok: false, text: refusedByTopic(change.reason_code), change }
    settle(one)
  }
  return { run, heard, missed: (rows: readonly DefinitionRow[]) => { snapshot(waiting, rows, give) } }
}

/**
 * A snapshot: the changes before it were missed. What it already shows as asked is done; what else
 * was accepted gets no word any more. What is known already stays as it is.
 */
function snapshot(waiting: ReadonlyMap<string, Waiting>, rows: readonly DefinitionRow[], give: (one: Waiting, outcome: Outcome) => void): void {
  for (const one of [...waiting.values()]) {
    const row = rows.find((d) => d.id === one.command.key)
    if (row !== undefined && one.command.shows?.(row) === true) give(one, { ok: true, data: one.data })
    else if (one.known !== null || one.accepted) give(one, { ok: false, text: LINK_LOST })
  }
}

/** While the page is shown and a strategy finishes trades, the list is read again and again. */
function rereader(store: Cell, read: () => Promise<void>) {
  let shown = false
  let timer: ReturnType<typeof setTimeout> | null = null
  const arm = (): void => {
    const wanted = shown && (store.get().rows?.some(isFinishing) ?? false)
    if (!wanted && timer !== null) { clearTimeout(timer); timer = null }
    else if (wanted && timer === null) timer = setTimeout(() => { timer = null; void read().then(arm) }, READ_AGAIN_MS)
  }
  store.subscribe(arm)
  return (next: boolean): void => { shown = next; arm() }
}

/** One store for one session of the page: a topic has one subscription at a time. */
export function createStudio(engine: StudioEngine) {
  const store = cell()
  const { read, overtake } = reader(engine, store)
  const waiting = commands(store, read)
  const show = rereader(store, read)
  let stop: (() => Promise<unknown>) | null = null
  let failed = false // the subscription may be gone

  const hear = (event: TopicEvent<Definitions, StudioChange>): void => {
    if (event.kind === 'delta') {
      waiting.heard(event.data)
      void read()
    } else if (event.kind === 'snapshot') {
      failed = false
      overtake()
      store.set({ rows: event.data.definitions, lost: null, unread: null })
      waiting.missed(event.data.definitions)
    } else if (event.kind === 'stale') {
      store.set({ lost: 'Changes were missed on the way.' })
    } else {
      failed = true
      store.set({ lost: why(event) })
    }
  }
  /** Lets the old subscription go without waiting for its answer, so there is never a second. */
  const subscribe = (): void => {
    failed = false
    void stop?.()
    stop = engine.watch(hear)
  }

  return {
    engine,
    get: store.get,
    subscribe: store.subscribe,
    run: waiting.run,
    refresh: (): void => { void read() },
    /** Closes what was said about a definition. */
    dismiss: (key: string): void => { store.set({ results: withResult(store.get().results, key, null) }) },
    /**
     * The page is shown: what was refused stays, the list is read again, and the topic is followed
     * anew should it have failed.
     */
    attach: (): void => {
      store.set({ results: new Map([...store.get().results].filter(([, result]) => !result.ok)) })
      if (stop === null || failed) subscribe()
      else if (store.get().rows !== null) void read()
      show(true)
    },
    detach: (): void => { show(false) },
    retry: subscribe,
    /** The session is over: stop following the topic. */
    end: (): void => {
      show(false)
      void stop?.()
      stop = null
    },
  }
}

export type Studio = ReturnType<typeof createStudio>
