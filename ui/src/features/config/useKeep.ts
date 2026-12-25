// The part of the Config page that the engine holds. Inside the app `backups.keep` takes its value
// from the engine and is saved to it; every other setting stays with the data of the page. In a
// browser there is no engine and this changes nothing.
import { useEffect, useMemo, useState, useSyncExternalStore, type Dispatch, type SetStateAction } from 'react'
import { configEngine, KEEP_ID } from '@/data/configEngine'
import type { Edits, Settings } from '@/data/settings'
import { createKeep, isBusy, type Keep, type KeepState } from './logic/keep'
import type { EngineRow } from './parts/engineRow'
import type { EngineChange } from './parts/ReviewDialog'

let shared: Keep | null | undefined
/** Lets the store go with the session, so that the next sign-in subscribes anew (21 §5). */
export function forgetKeep(): void {
  shared?.end()
  shared = undefined
}

/** One store for one session of the page: a topic has one subscription at a time. */
function sharedKeep(): Keep | null {
  if (shared === undefined) {
    const engine = configEngine()
    shared = engine === null ? null : createKeep(engine)
  }
  return shared
}

const NOTHING: KeepState = { value: null, unread: null, lost: null, save: null }
const never = (): (() => void) => () => undefined
const without = (edits: Edits): Edits => Object.fromEntries(Object.entries(edits).filter(([id]) => id !== KEEP_ID))
const text = (value: number | null): string => (value === null ? '—' : String(value))

function rowOf(state: KeepState, retry: () => void): EngineRow {
  const locked = state.value === null || isBusy(state.save)
  const say = (tone: 'why' | 'warn', words: string, again: (() => void) | null = null): EngineRow => ({ id: KEEP_ID, locked, note: { tone, text: words }, retry: again })
  if (state.unread !== null) return say('warn', `The engine’s value is not known. ${state.unread}`, retry)
  if (state.lost !== null) return say('warn', `This value may be out of date. ${state.lost}`, retry)
  if (state.value === null) return say('why', 'Reading the value from the engine…')
  if (isBusy(state.save)) return say('why', 'Locked while the engine answers for the last save.')
  // ADR-0036 point 28: the setting is stored and served, and nothing acts on it yet.
  return say('why', `The engine holds ${text(state.value)}. No backups are made yet.`)
}

export function useKeep(given: Settings, edits: Edits, setEdits: Dispatch<SetStateAction<Edits>>) {
  const [keep] = useState(sharedKeep)
  const state = useSyncExternalStore(keep?.subscribe ?? never, keep?.get ?? (() => NOTHING))
  const held = keep !== null
  useEffect(() => { keep?.attach() }, [keep])
  // A value that was applied, or that the engine holds, is no longer an edit; anything else typed stays.
  useEffect(() => {
    const done = [state.save?.kind === 'applied' ? state.save.sent : null, state.value === null ? null : String(state.value)]
    setEdits((e) => (KEEP_ID in e && done.includes(String(e[KEEP_ID])) ? without(e) : e))
  }, [state.save, state.value, setEdits])
  const s = useMemo(() => (held ? { ...given, fields: given.fields.map((f) => (f.id === KEEP_ID ? { ...f, value: text(state.value) } : f)) } : given), [given, held, state.value])
  const field = s.fields.find((f) => f.id === KEEP_ID)
  const typed = held ? edits[KEEP_ID] : undefined
  const others = useMemo(() => (held ? without(edits) : edits), [held, edits])
  const change: EngineChange | null = typed === undefined || field === undefined ? null
    : { label: field.label, from: text(state.value), to: String(typed), activation: field.activation_text, busy: isBusy(state.save) }
  return {
    s,
    others,
    change,
    label: field?.label ?? KEEP_ID,
    save: state.save,
    value: text(state.value),
    row: held ? rowOf(state, () => { keep.attach() }) : null,
    /** A sentence on what the page's own tools leave out, said only where there is an engine. */
    aside: (sentence: string): string => (held ? ` ${sentence}` : ''),
    /** The rows' problems with the engine's refusal on its row, while the edit is what was refused. */
    problems: (others: Readonly<Record<string, string>>): Readonly<Record<string, string>> => (state.save?.kind === 'refused' && String(typed) === state.save.sent ? { ...others, [KEEP_ID]: state.save.reason } : others),
    dismiss: (): void => { keep?.dismiss() },
    /** Typing in the engine's setting again puts away what was said about the last save. */
    typing: (next: Edits): void => { if (next[KEEP_ID] !== typed) keep?.dismiss() },
    /** Sends the engine's part of the edits, if there is one, and gives what stays unsaved. */
    send: (): Edits => {
      if (typed === undefined) return {}
      void keep?.save(String(typed))
      return { [KEEP_ID]: typed }
    },
    /** What is taken from a bundle: not the engine's setting. */
    taken: (changes: Edits): Edits => (held ? without(changes) : changes),
  }
}
