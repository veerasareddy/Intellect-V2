import { useEffect, useRef, useState } from 'react'
import { discardDraft, saveDraft, type Check, type DefinitionDetail, type ScannerBody, type StrategyBody } from '@/data/studio'
import { failureText } from '@/shared/failureText'
import type { Result } from '../lifecycle'
export type SaveState = 'saved' | 'saving' | 'failed'
const DELAY_MS = 600
/** A draft with nothing stored yet is saved at once, so the check beside it is of what is on screen, not of nothing. */
const isNew = (def: DefinitionDetail): boolean => Object.keys(def.body).length === 0
interface Waiting<B> { readonly id: string; readonly body: B; readonly version: number | null }
/**
 * The scanner or strategy being edited: every change is kept at once on screen, saved a moment later, and checked by the engine, which sends back what is wrong. `undo` steps back.
 * Only a change is saved, so looking at a definition never creates a draft; a change not yet saved when the editor closes is saved on the way out, so it is never lost.
 */
export function useDraft<B extends ScannerBody | StrategyBody>(def: DefinitionDetail, initial: B, onSaved: () => void) {
  const [body, setBody] = useState<B>(initial)
  const [history, setHistory] = useState<B[]>([])
  const [check, setCheck] = useState<Check | null>(isNew(def) ? null : def.check)
  const [state, setState] = useState<SaveState>('saved')
  const [problem, setProblem] = useState<string | null>(null)
  const [edited, setEdited] = useState(def.has_draft)
  const changed = useRef(isNew(def))
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const immediate = useRef(isNew(def))
  const waiting = useRef<Waiting<B> | null>(null)
  const saved = useRef(onSaved)
  useEffect(() => { saved.current = onSaved })
  useEffect(() => {
    if (!changed.current) return
    setState('saving')
    waiting.current = { id: def.id, body, version: def.version }
    const id = setTimeout(() => {
      waiting.current = null
      void saveDraft(def.id, body, def.version).then((r) => {
        if (r.ok) { immediate.current = false; setState('saved'); setProblem(null); setCheck(r.data.check); saved.current() } else { setState('failed'); setProblem(failureText(r.failure)) }
      })
    }, immediate.current ? 0 : DELAY_MS)
    timer.current = id
    return () => { clearTimeout(id) }
  }, [body, def.id, def.version])
  useEffect(() => () => { const w = waiting.current; if (w !== null) void saveDraft(w.id, w.body, w.version) }, [])
  const edit = (next: B): void => { changed.current = true; setEdited(true); setHistory((h) => [...h.slice(-49), body]); setBody(next); setState('saving') }
  const undo = (): void => { const last = history[history.length - 1]; if (last === undefined) return; changed.current = true; setEdited(true); setHistory((h) => h.slice(0, -1)); setBody(last); setState('saving') }
  /** Throw the changes away: nothing waiting is saved afterwards, and the running version is what is left. */
  const discard = async (): Promise<Result> => {
    clearTimeout(timer.current)
    waiting.current = null
    const was = changed.current
    changed.current = false
    const r = await discardDraft(def.id)
    if (!r.ok) { changed.current = was; return { ok: false, text: failureText(r.failure) } }
    return { ok: true, text: 'Changes discarded. What runs was not touched.' }
  }
  return { body, edit, undo, discard, edited, canUndo: history.length > 0, check, state, problem }
}
