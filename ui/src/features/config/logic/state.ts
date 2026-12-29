// What the page holds of the configuration: the manifest, the values in force and what waits, as the
// engine last gave them, and what the owner has typed and not saved. A value changes only by an
// answer or a message of the engine, never by a typed one.
import type { Answer } from '@/data/bridge'
import type { ConfigEngine, Values } from '@/data/config/engine'
import type { Edits } from '@/data/config/fields'
import type { ConfigSchema, ConfigWaitingItem } from '@/contract/types'
export interface ConfigState {
  /** Null while the engine has not given the manifest. */
  readonly schema: ConfigSchema | null
  readonly values: Values
  /** The latest version of the configuration; null while no read has come. */
  readonly version: number | null
  readonly waiting: readonly ConfigWaitingItem[]
  /** Why the topic is out of step, so that the values may be old. */
  readonly lost: string | null
  /** Why the last read gave no values. */
  readonly unread: string | null
  /** Whether a played day is loaded, as the engine says; null while it has not. */
  readonly played: boolean | null
  readonly edits: Edits
}
type Failure = Exclude<Answer<never>, { readonly kind: 'answer' }>
/** The engine refuses every change until it is started again (16 §7). */
export const HALTED = 'HALTED_RESUME_REQUIRED'
export const STOPPED = `The engine has stopped taking changes. Quit the app and start it again; the version it then shows is the one that was saved. (${HALTED})`
export const why = (f: Failure): string => (f.kind === 'refused' ? `${f.refusal.message} (${f.refusal.reason_code})` : f.message)
/** A step of the owner's: what it gave, or why it did not. */
export type Step<T> = { readonly ok: true; readonly data: T } | { readonly ok: false; readonly text: string }
export function cell() {
  let state: ConfigState = { schema: null, values: {}, version: null, waiting: [], lost: null, unread: null, played: null, edits: {} }
  const readers = new Set<() => void>()
  return {
    get: (): ConfigState => state,
    set: (next: Partial<ConfigState>): void => {
      state = { ...state, ...next }
      readers.forEach((told) => { told() })
    },
    subscribe: (told: () => void): (() => void) => {
      readers.add(told)
      return () => { readers.delete(told) }
    },
  }
}
export type Cell = ReturnType<typeof cell>
const TRIES = 3
/** Reads the manifest once, then every section. Only the last read counts, and every section must name one version. */
export function reader(engine: ConfigEngine, store: Cell) {
  let reads = 0
  let asked: Promise<Answer<ConfigSchema>> | null = null
  /** One question for the manifest at a time, and a new one after a failed answer. */
  const manifest = (): Promise<Answer<ConfigSchema>> => {
    asked ??= engine.schema().then((given) => { if (given.kind !== 'answer') asked = null; return given })
    return asked
  }
  const sections = (schema: ConfigSchema) => Promise.all([...new Set(schema.fields.map((f) => f.section))].map((name) => engine.section(name)))
  return async (): Promise<void> => {
    const mine = ++reads
    let schema = store.get().schema
    if (schema === null) {
      const given = await manifest()
      if (mine !== reads) return
      if (given.kind !== 'answer') { store.set({ unread: why(given) }); return }
      schema = given.data
    }
    for (let attempt = 0; attempt < TRIES; attempt += 1) {
      const answers = await sections(schema)
      if (mine !== reads) return
      const bad = answers.find((one) => one.kind !== 'answer')
      if (bad !== undefined) { store.set({ schema, unread: why(bad) }); return }
      const given = answers.flatMap((one) => (one.kind === 'answer' ? [one.data] : []))
      const version = given[0]?.version ?? null
      if (given.some((one) => one.version !== version)) continue
      store.set({ schema, values: Object.assign({}, ...given.map((one) => one.values)) as Values, version, waiting: given.flatMap((one) => one.waiting), unread: null })
      return
    }
    store.set({ schema, unread: 'The sections changed while they were read.' })
  }
}
