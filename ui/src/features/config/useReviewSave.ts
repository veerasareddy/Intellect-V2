import { useEffect, useState } from 'react'
import { applyChanges, reviewChanges, type Applied, type Edits, type Review } from '@/data/settings'
import { failureText } from '@/shared/failureText'
type ReviewState =
  | { readonly status: 'loading' }
  | { readonly status: 'ready'; readonly review: Review }
  | { readonly status: 'failed'; readonly message: string }
interface Result {
  readonly state: ReviewState
  readonly saving: boolean
  /** The engine's reasons, by setting id, when it refused the save: shown on the rows they belong to. */
  readonly refused: Readonly<Record<string, string>>
  readonly message: string | null
  readonly save: (note: string) => void
}
const errorsOf = (evidence: Readonly<Record<string, unknown>> | undefined): Record<string, string> => {
  const raw = evidence?.errors
  if (typeof raw !== 'object' || raw === null) return {}
  return Object.fromEntries(Object.entries(raw).filter((e): e is [string, string] => typeof e[1] === 'string'))
}
/** What the review holds when no change is its own: there is nothing to ask and nothing to send. */
const NOTHING: Review = { can_apply: true, rows: [], effects: {} }
/** Asks the engine what the typed changes would do when the review opens, and saves them all as one new version, or says why not. */
export function useReviewSave(open: boolean, edits: Edits, onSaved: (saved: Applied | null) => void): Result {
  const [state, setState] = useState<ReviewState>({ status: 'loading' })
  const [saving, setSaving] = useState(false)
  const [refused, setRefused] = useState<Record<string, string>>({})
  const [message, setMessage] = useState<string | null>(null)
  useEffect(() => {
    if (!open) return
    let alive = true
    setState({ status: 'loading' }); setRefused({}); setMessage(null)
    if (Object.keys(edits).length === 0) { setState({ status: 'ready', review: NOTHING }); return }
    void reviewChanges(edits).then((r) => { if (alive) setState(r.ok ? { status: 'ready', review: r.data } : { status: 'failed', message: failureText(r.failure) }) })
    return () => { alive = false }
  }, [open, edits])
  const save = (note: string): void => {
    if (Object.keys(edits).length === 0) { onSaved(null); return }
    setSaving(true); setMessage(null)
    void applyChanges(edits, note).then((r) => {
      setSaving(false)
      if (r.ok) { onSaved(r.data); return }
      setRefused(r.failure.kind === 'http' ? errorsOf(r.failure.evidence) : {})
      setMessage(failureText(r.failure))
    })
  }
  return { state, saving, refused, message, save }
}
