import { useState } from 'react'
import { switchConflict, switchInstrument, type SwitchConflict } from '@/data/manual'
import { failureText } from '@/shared/failureText'
export interface Conflict extends SwitchConflict { readonly to: string }
export interface Switcher {
  /** The instrument being switched to, while the engine answers: the switching banner. */
  readonly switching: string | null
  readonly conflict: Conflict | null
  readonly error: string | null
  readonly request: (to: string) => void
  readonly confirm: () => void
  readonly cancel: () => void
}
/**
 * Switching the instrument (REQ-UI-022). The engine refuses with SWITCH_CONFLICT while the current instrument has open
 * exposure; the owner then sees what is in the way and may switch anyway. Nothing switches without that second step.
 */
export function useSwitch(current: string, onSwitched: () => void): Switcher {
  const [switching, setSwitching] = useState<string | null>(null)
  const [conflict, setConflict] = useState<Conflict | null>(null)
  const [error, setError] = useState<string | null>(null)
  const run = async (to: string, confirmed: boolean): Promise<void> => {
    setSwitching(to); setError(null)
    const result = await switchInstrument(to, confirmed)
    setSwitching(null)
    if (result.ok) { setConflict(null); onSwitched(); return }
    const evidence = result.failure.kind === 'http' && result.failure.reasonCode === 'SWITCH_CONFLICT' ? switchConflict(result.failure.evidence) : null
    if (evidence) setConflict({ ...evidence, to })
    else setError(`Could not switch to ${to}: ${failureText(result.failure)}`)
  }
  return {
    switching, conflict, error,
    request: (to) => { if (to !== current && switching === null) void run(to, false) },
    confirm: () => { if (conflict) void run(conflict.to, true) },
    cancel: () => { setConflict(null) },
  }
}
