import { useEffect, useState } from 'react'
import type { Values } from '@/data/config/engine'
import type { Edits } from '@/data/config/fields'
import type { Prepared } from './logic/prepare'
import type { Settled } from './logic/settle'
import type { Step } from './logic/state'
type State =
  | { readonly status: 'checking' }
  | { readonly status: 'ready'; readonly prepared: Prepared }
  | { readonly status: 'failed'; readonly text: string }
interface Result {
  readonly state: State
  readonly saving: boolean
  /** The engine's reasons, by setting id, when it refused the change: shown on the rows they belong to. */
  readonly refused: Readonly<Record<string, string>>
  readonly message: string | null
  readonly corrections: Edits
  readonly correct: (next: Edits) => void
  /** Checks the change again with the corrections of the values that the check refused. */
  readonly again: () => void
  readonly save: (password: string | null) => void
}
/**
 * Asks the engine to check a change when the dialog opens, and sends it when the owner says so. The
 * engine's check is the one that says what the change does and whether it needs the password; this
 * only holds the answer (19 §4, "Config check").
 */
export function useChange(make: (() => Promise<Step<Prepared>>) | null, convert: (edits: Edits) => Values, onSaved: (prepared: Prepared, settled: Extract<Settled, { kind: 'applied' }>) => void): Result {
  const [state, setState] = useState<State>({ status: 'checking' })
  const [saving, setSaving] = useState(false)
  const [refused, setRefused] = useState<Record<string, string>>({})
  const [message, setMessage] = useState<string | null>(null)
  const [corrections, setCorrections] = useState<Edits>({})
  const take = (step: Step<Prepared>): void => { setState(step.ok ? { status: 'ready', prepared: step.data } : { status: 'failed', text: step.text }) }
  useEffect(() => {
    if (make === null) return
    let alive = true
    setState({ status: 'checking' }); setRefused({}); setMessage(null); setCorrections({}); setSaving(false)
    void make().then((step) => { if (alive) take(step) })
    return () => { alive = false }
  }, [make])
  const again = (): void => {
    if (state.status !== 'ready' || state.prepared.correct === null) return
    setState({ status: 'checking' }); setRefused({}); setMessage(null)
    void state.prepared.correct(convert(corrections)).then(take)
  }
  const save = (password: string | null): void => {
    if (state.status !== 'ready') return
    const { prepared } = state
    setSaving(true); setMessage(null)
    void prepared.commit(password).then((settled) => {
      setSaving(false)
      if (settled.kind === 'applied') { onSaved(prepared, settled); return }
      setRefused(settled.kind === 'rejected' ? settled.problems : {})
      setMessage(settled.text)
    })
  }
  return { state, saving, refused, message, corrections, correct: setCorrections, again, save }
}
