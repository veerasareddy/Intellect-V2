// Previewing and applying a Studio draft (19-api: /v1/studio/definitions/{id}/preview and /apply). The screen shows what the engine says: what the draft would have done on recorded
// bars, and whether it was accepted. It never decides whether a draft may run (REQ-STU-016).
import { z } from 'zod'
import { postJson } from './http'
const verdict = z.enum(['PASS', 'FAIL', 'SKIP'])
const recording = z.object({ path: z.array(z.number()), on: z.string(), frame: z.string(), type: z.string(), result: z.enum(['PASS', 'FAIL', 'SKIP', 'NOT_EVALUATED']), reason: z.string().optional() })
const gate = z.object({ name: z.string(), verdict, recorded: z.array(recording), note: z.string().optional() })
const outcome = z.enum(['SIGNAL', 'ENTRY', 'BYPASSED', 'OUTSIDE_WINDOW', 'COOLING', 'ONLY_IF_FAILED', 'ONLY_IF_SKIPPED', 'NO_STRIKE', 'NO_GO_WAIT', 'NO_GO', 'INSUFFICIENT_DATA'])
const sample = z.object({ at: z.string(), outcome, scanner: z.string(), contract: z.string().nullable(), strike: z.number().nullable(), premium: z.number().nullable(), gates: z.array(gate) })
const tally = z.object({ gate: z.string(), path: z.array(z.number()), type: z.string(), on: z.string(), frame: z.string(), pass: z.number(), fail: z.number(), skip: z.number(), not_evaluated: z.number() })
const preview = z.object({
  engine: z.literal('REPLAY'), label: z.string(), kind: z.enum(['SCANNER', 'STRATEGY']), draft_hash: z.string(), sessions: z.number(), from: z.string(), to: z.string(),
  counts: z.array(z.object({ key: z.string(), count: z.number() })), samples: z.array(sample), samples_total: z.number(), skipped: z.array(z.object({ code: z.string(), count: z.number() })), conditions: z.array(tally), notes: z.array(z.string()),
})
const previewed = z.object({ id: z.string(), preview })
const applied = z.object({ id: z.string(), state: z.enum(['DRAFT', 'ACTIVE', 'PAUSED']), version: z.number(), plan_epoch: z.number(), phase: z.literal('ACCEPTED') })
export type Preview = z.infer<typeof preview>
export type PreviewSample = z.infer<typeof sample>
export type PreviewTally = z.infer<typeof tally>
export type PreviewOutcome = z.infer<typeof outcome>
/** Replay the draft read-only over the last five sessions of recorded bars. Nothing is placed or sent. */
export const previewDefinition = (id: string) => postJson(`/api/studio/definitions/${encodeURIComponent(id)}/preview`, {}, previewed)
/** Make the draft the next version. The engine refuses unless this exact draft was previewed. */
export const applyDefinition = (id: string, draftHash: string, baseVersion: number | null) => postJson(`/api/studio/definitions/${encodeURIComponent(id)}/apply`, { draft_hash: draftHash, ...(baseVersion === null ? {} : { base_version: baseVersion }) }, applied)
