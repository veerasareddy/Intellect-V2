import { useState } from 'react'
import { duplicateDefinition, type DefinitionRow } from '@/data/studio'
import { failureText } from '@/shared/failureText'
import { runLifecycle, type Result } from './lifecycle'
/** The lifecycle commands of one definition (pause, resume, duplicate) with what the engine said, and `done` to show a result of any other command the same way. */
export function useActions(row: DefinitionRow, onChanged: () => void, onSelect: (id: string) => void) {
  const [result, setResult] = useState<Result | null>(null)
  const [busy, setBusy] = useState(false)
  const [refresh, setRefresh] = useState(0)
  const done = (r: Result): void => { setBusy(false); setResult(r); setRefresh((k) => k + 1); onChanged() }
  const lifecycle = (which: 'pause' | 'resume'): void => { setBusy(true); setResult(null); void runLifecycle(row, which).then(done) }
  const copy = (): void => {
    setBusy(true); setResult(null)
    void duplicateDefinition(row.id).then((r) => { if (r.ok) { setBusy(false); onChanged(); onSelect(r.data.id) } else done({ ok: false, text: failureText(r.failure) }) })
  }
  return { result, busy, refresh, done, pause: () => { lifecycle('pause') }, resume: () => { lifecycle('resume') }, copy }
}
