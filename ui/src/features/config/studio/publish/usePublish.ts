import { useState } from 'react'
import type { Check, DefinitionDetail } from '@/data/studio'
import { applyDefinition, previewDefinition, type Preview } from '@/data/studioPublish'
import { failureText } from '@/shared/failureText'
import type { Result } from '../lifecycle'
import type { SaveState } from '../builder/useDraft'
/** What the simulator does with an applied definition. It records the version and the plan epoch; it does not yet trade from a new or changed one, so the screen says so. */
const NOT_TRADED = 'The simulator does not trade from new or changed definitions yet. Preview shows what they would do.'
type Busy = 'preview' | 'apply' | null
interface Inputs { readonly def: DefinitionDetail; readonly check: Check | null; readonly state: SaveState; readonly edited: boolean; readonly onApplied: (r: Result) => void }
/** Why Apply is not available yet, in words, or nothing when it is. The engine decides again when Apply is pressed: this only explains the button. */
export function applyHint(i: { check: Check | null; state: SaveState; edited: boolean; preview: Preview | null }): string | null {
  if (i.state === 'saving') return 'Saving your changes…'
  if (i.state === 'failed') return 'Your changes could not be saved.'
  if (!i.edited) return 'No changes to apply.'
  if (i.check?.valid !== true) return 'Fix what the check lists first.'
  return i.preview?.draft_hash === i.check.draft_hash ? null : 'Preview this draft first. Apply needs a preview of exactly what is on screen.'
}
/** Preview and Apply for the draft on screen. A preview belongs to the draft it was run on: change the draft and it no longer counts. */
export function usePublish({ def, check, state, edited, onApplied }: Inputs) {
  const [preview, setPreview] = useState<Preview | null>(null)
  const [busy, setBusy] = useState<Busy>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const current = preview !== null && check !== null && preview.draft_hash === check.draft_hash
  const hint = applyHint({ check, state, edited, preview })
  const canPreview = busy === null && state === 'saved' && check?.valid === true
  const runPreview = (): void => {
    setBusy('preview'); setProblem(null)
    void previewDefinition(def.id).then((r) => { setBusy(null); if (r.ok) setPreview(r.data.preview); else setProblem(failureText(r.failure)) })
  }
  const apply = (): void => {
    if (check === null) return
    setBusy('apply'); setProblem(null)
    void applyDefinition(def.id, check.draft_hash, def.version).then((r) => {
      setBusy(null)
      if (r.ok) onApplied({ ok: true, text: `Applied as version ${String(r.data.version)} at plan epoch ${String(r.data.plan_epoch)}${r.data.state === 'PAUSED' ? ', and it stays paused until you resume it' : ''}. ${NOT_TRADED}` })
      else setProblem(failureText(r.failure))
    })
  }
  return { preview, current, busy, problem, hint, canPreview, canApply: busy === null && hint === null, runPreview, apply }
}
export type Publishing = ReturnType<typeof usePublish>
