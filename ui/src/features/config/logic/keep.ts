// The state of the one setting the engine holds: its value as the engine last gave it, and what
// became of the last save. Every change comes from an answer of the engine; a typed value is never
// taken for the value.
import { z } from 'zod'
import type { Answer, TopicEvent } from '@/data/bridge'
import { KEEP_ID, type ConfigEngine } from '@/data/configEngine'
import type { ConfigOutcome, ConfigSnapshot } from '@/contract/types'

/** How long a save may take before it is shown as not confirmed. */
export const WAIT_MS = 10_000

/** `sent` is the text of the save, as typed. */
export type Save = { readonly sent: string } & (
  | { readonly kind: 'sending' }
  | { readonly kind: 'waiting' }
  | { readonly kind: 'applied'; readonly version: number }
  /** `unsent`: nothing was applied, and the engine gave no refusal. */
  | { readonly kind: 'refused' | 'unsent' | 'unconfirmed'; readonly reason: string })

export interface KeepState {
  /** Null while the engine has not given it, or when it can no longer be told. */
  readonly value: number | null
  /** Why the last read gave no value. */
  readonly unread: string | null
  /** Why the value may be old: changes on the topic may have been missed. */
  readonly lost: string | null
  readonly save: Save | null
}

export const isBusy = (save: Save | null): boolean => save?.kind === 'sending' || save?.kind === 'waiting'

/** The engine refuses every change until it is started again (16 §7). */
const HALTED = 'HALTED_RESUME_REQUIRED'
const STOPPED = `The engine has stopped taking changes. Quit the app and start it again; the value it shows then is the one that was saved. (${HALTED})`

type Failure = Exclude<Answer<never>, { readonly kind: 'answer' }>
function why(f: Failure): string {
  if (f.kind !== 'refused') return f.message
  return f.refusal.reason_code === HALTED ? STOPPED : `${f.refusal.message} (${f.refusal.reason_code})`
}

/** The words of a code (05 §5). An outcome carries the code alone, and most codes say more in their problems. */
const words = (reasonCode: string): string => (reasonCode === 'JOURNAL_BUSY'
  ? 'This was not saved, because too much waits to be written at this moment. Nothing was changed. Try it again in a moment.'
  : 'Nothing was changed; try it again, and if it is refused again, quit the app and start it again.')

const problems = z.object({ problems: z.array(z.object({ problem: z.string() })).min(1) })
function rejection(reasonCode: string, evidence: Readonly<Record<string, unknown>>): string {
  const read = problems.safeParse(evidence)
  return `${read.success ? read.data.problems.map((p) => p.problem).join('; ') : words(reasonCode)} (${reasonCode})`
}

/** The outcome of a command: every one but that of values that waited. */
type Finished = Exclude<ConfigOutcome, { readonly state: 'IN_FORCE' }>

/** Whether the value can be another one after it. */
const mayChange = (outcome: ConfigOutcome): boolean => (outcome.state === 'IN_FORCE'
  ? outcome.fields.some((taken) => taken.field === KEEP_ID)
  : outcome.state === 'APPLIED')

/** What became of the save whose apply has this outcome. */
function finished(sent: string, outcome: Finished): Save {
  if (outcome.state === 'APPLIED') return { kind: 'applied', sent, version: outcome.version }
  // HALTED on the topic is not a refusal: the record may be stored, and only the next start shows it.
  if (outcome.reason_code === HALTED) return { kind: 'unconfirmed', sent, reason: STOPPED }
  return { kind: 'refused', sent, reason: rejection(outcome.reason_code, outcome.evidence) }
}

function cell() {
  let state: KeepState = { value: null, unread: null, lost: null, save: null }
  const readers = new Set<() => void>()
  return {
    get: (): KeepState => state,
    set: (next: Partial<KeepState>): void => {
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

/** Reads the value. Only the answer of the last read counts. */
function reader(engine: ConfigEngine, store: Cell) {
  let reads = 0
  return async (): Promise<void> => {
    const mine = ++reads
    const answer = await engine.read()
    if (mine !== reads) return
    const value = answer.kind === 'answer' ? answer.data.values[KEEP_ID] : undefined
    // Another kind of value is not turned into a number: it counts as no value.
    if (typeof value === 'number' && Number.isSafeInteger(value)) store.set({ value, unread: null })
    else store.set({ value: null, unread: answer.kind === 'answer' ? 'The engine’s answer holds no value for this setting.' : why(answer) })
  }
}

/** An apply that was sent and has no outcome yet. The answer brings its id, and the topic can be faster: `early` is what came before it. */
interface Applying { readonly sent: string; id: string | null; readonly early: Finished[] }

/** Why this text is not sent, or null. */
function unsendable(text: string, heard: boolean): string | null {
  if (!/^-?\d+$/.test(text) || !Number.isSafeInteger(Number(text))) return `Nothing was sent: “${text}” is not a whole number.`
  return heard ? null : 'Nothing was sent: the connection to the engine is not ready. Save again in a moment, or press Try again if the row offers it.'
}

/** One save at a time: the draft, its apply, and the wait for what the topic says came of it. */
function saver(engine: ConfigEngine, store: Cell, read: () => Promise<void>) {
  let run = 0 // the save that answers may still speak for
  let applying: Applying | null = null
  let timer: ReturnType<typeof setTimeout> | undefined

  const end = (save: Save): void => {
    clearTimeout(timer)
    store.set({ save })
    // An unconfirmed one still waits for its outcome: the engine says later when the record was stored after all (10 §2).
    if (save.kind === 'unconfirmed') void read()
    else applying = null
  }
  const apply = async (mine: number, sent: string, draftHash: string): Promise<void> => {
    const sending: Applying = { sent, id: null, early: [] }
    applying = sending
    const accepted = await engine.apply(draftHash)
    if (mine !== run) return
    if (accepted.kind === 'refused') end({ kind: 'refused', sent, reason: why(accepted) })
    else if (accepted.kind === 'bridge_error') {
      applying = null // the bridge made the id and only the answer brings it here, so no outcome can be told to be its own
      if (isBusy(store.get().save)) end({ kind: 'unconfirmed', sent, reason: accepted.message })
    } else {
      sending.id = accepted.data.command_id
      if (store.get().save?.kind === 'sending') store.set({ save: { kind: 'waiting', sent } })
      const own = sending.early.filter((outcome) => outcome.command_id === sending.id).at(-1)
      if (own !== undefined) end(finished(sent, own))
    }
  }
  const send = async (value: number, sent: string): Promise<void> => {
    const mine = ++run
    end({ kind: 'sending', sent })
    timer = setTimeout(() => {
      if (applying !== null) { end({ kind: 'unconfirmed', sent, reason: 'The engine’s answer did not come in time.' }); return }
      run += 1 // the draft was not applied, and now never will be
      end({ kind: 'unsent', sent, reason: 'Nothing was applied: the engine did not answer in time.' })
    }, WAIT_MS)
    const draft = await engine.saveDraft(value)
    if (mine !== run) return
    if (draft.kind === 'refused') end({ kind: 'refused', sent, reason: why(draft) })
    else if (draft.kind === 'bridge_error') end({ kind: 'unsent', sent, reason: `Nothing was applied: ${draft.message}` })
    else await apply(mine, sent, draft.data.draft_hash)
  }

  return {
    save: async (text: string, heard: boolean): Promise<void> => {
      if (isBusy(store.get().save)) return
      const reason = unsendable(text, heard)
      if (reason === null) await send(Number(text), text)
      else end({ kind: 'unsent', sent: text, reason })
    },
    /** An outcome on the topic. It is this save's only when it names the command of its apply. */
    outcome: (outcome: Finished): void => {
      if (applying?.id === null) applying.early.push(outcome)
      else if (applying?.id === outcome.command_id) end(finished(applying.sent, outcome))
      // Somebody else's change: the old notice is over.
      else if (outcome.state === 'APPLIED' && applying === null && !isBusy(store.get().save)) store.set({ save: null })
    },
  }
}

/** One store for the whole session: it subscribes once and outlives the screen. */
// The engine holds one draft at a time: a second store would replace this one's draft, so the next setting joins this store.
export function createKeep(engine: ConfigEngine) {
  const store = cell()
  const read = reader(engine, store)
  const saving = saver(engine, store, read)
  let stop: (() => Promise<unknown>) | null = null
  let failed = false // the subscription may be gone
  let heard = false // a snapshot has come and nothing was missed since

  const hear = (event: TopicEvent<ConfigSnapshot, ConfigOutcome>): void => {
    if (event.kind === 'delta') {
      const outcome = event.data
      // A value that waited took effect: that answers no command, so it ends no save and no notice.
      if (outcome.state !== 'IN_FORCE') saving.outcome(outcome)
      if (mayChange(outcome)) {
        store.set({ value: null, unread: null })
        void read()
      }
      return
    }
    heard = event.kind === 'snapshot'
    if (event.kind === 'snapshot') {
      failed = false
      store.set({ lost: null })
      void read()
    } else if (event.kind === 'stale') {
      failed = true
      store.set({ lost: 'Changes were missed on the way.' })
    } else {
      failed = true
      store.set({ lost: why(event) })
    }
  }
  const resubscribe = async (): Promise<void> => {
    failed = false
    await stop?.()
    stop = engine.watch(hear)
  }

  return {
    get: store.get,
    subscribe: store.subscribe,
    /** The page is shown: the topic is followed and the value read. */
    attach: (): void => {
      if (stop === null) stop = engine.watch(hear)
      else if (failed) void resubscribe()
      void read()
    },
    save: (text: string): Promise<void> => saving.save(text, heard),
    /** The session is over: stop following the topic. */
    end: (): void => {
      void stop?.()
      stop = null
    },
    /** Puts away the notice of a save that has ended. */
    dismiss: (): void => { if (!isBusy(store.get().save)) store.set({ save: null }) },
  }
}

export type Keep = ReturnType<typeof createKeep>
