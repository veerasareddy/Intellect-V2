import { pauseDefinition, resumeDefinition, type DefinitionRow } from '@/data/studio'
import { failureText } from '@/shared/failureText'
export interface Result { readonly ok: boolean; readonly text: string }
/** Pause or resume one definition and say, in words, what the engine accepted or why it refused. */
export async function runLifecycle(row: Pick<DefinitionRow, 'id' | 'version'>, which: 'pause' | 'resume'): Promise<Result> {
  const r = await (which === 'pause' ? pauseDefinition : resumeDefinition)(row.id, row.version)
  if (!r.ok) return { ok: false, text: failureText(r.failure) }
  return { ok: true, text: `${which === 'pause' ? 'Paused' : 'Resumed'}. Accepted at plan epoch ${String(r.data.plan_epoch)}${r.data.cleanup_complete ? ', and nothing is left to clean up' : ''}.` }
}
