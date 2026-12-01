import { useState } from 'react'
import type { DefinitionRow } from '@/data/studio'
import { runLifecycle, type Result } from './lifecycle'
/** Switching a definition on or off from the list: one at a time, with what the engine said shown above the list. */
export function useLifecycle(onChanged: () => void) {
  const [busy, setBusy] = useState<string | null>(null)
  const [result, setResult] = useState<Result | null>(null)
  const toggle = (row: DefinitionRow): void => {
    setBusy(row.id); setResult(null)
    void runLifecycle(row, row.state === 'ACTIVE' ? 'pause' : 'resume').then((r) => { setBusy(null); setResult({ ok: r.ok, text: `${row.name}: ${r.text}` }); onChanged() })
  }
  return { busy, result, toggle, show: setResult }
}
