// What the builder of the Studio reads from the engine (19 §4): the rule catalogue it is made from,
// and what a preview of a draft would have done. Both are passed on as the engine sent them.
import { z } from 'zod'
import type {
  CatalogueInput, CatalogueParam, CatalogueRelation, CatalogueRule, ConditionGroup, ConditionNode, ConditionTally,
  PresetConditions, PreviewGate, PreviewSample, StudioCatalogue, StudioPreviewed,
} from '@/contract/types'
import { contractSchema } from './bridge'
const text = z.string()
const count = z.number().int().nonnegative()
const FRAME = z.enum(['1m', '2m', '5m', '10m', '15m', '30m', '1h', '1d'])
const condition = z.object({ type: text, look_at: text, time_frame: FRAME }).catchall(z.union([z.number(), text]))
const node: z.ZodType<ConditionNode> = z.lazy(() => z.union([group, condition]))
export const group: z.ZodType<ConditionGroup> = z.lazy(() => z.strictObject({ group: z.enum(['ALL', 'ANY', 'NOT']), members: z.array(node) }))
const option = z.strictObject({ key: text, text })
const valueType = z.union([
  z.strictObject({ int: z.strictObject({ min: z.number().int(), max: z.number().int(), default: z.number().int() }) }),
  z.strictObject({ decimal: z.strictObject({ min: text, max: text, default: text }) }),
  z.strictObject({ choice: z.strictObject({ options: z.array(option), default: text }) }),
])
const param = contractSchema<CatalogueParam>()(z.strictObject({ name: text, label: text, value_type: valueType }))
const input = contractSchema<CatalogueInput>()(z.strictObject({ look_at: text, time_frames: z.array(FRAME) }))
const relation = contractSchema<CatalogueRelation>()(z.strictObject({
  relation: z.enum(['above', 'bullish', 'up', 'below', 'bearish', 'down', 'crosses_above', 'crosses_below', 'at_least', 'at_most', 'no_more_than', 'rising', 'falling', 'green', 'red']),
  at_equality: z.enum(['PASS', 'FAIL', 'OLD_SIDE', 'NEITHER']),
}))
const rule = contractSchema<CatalogueRule>()(z.strictObject({
  type: text, label: text, family: text, sentence: text, params: z.array(param), inputs: z.array(input),
  relations: z.array(relation), warmup_bars: count, semantics: text, since: count,
}))
const preset = contractSchema<PresetConditions>()(z.strictObject({ standard: group, strict: group }))
export const CATALOGUE = contractSchema<StudioCatalogue>()(z.strictObject({
  version: count, rules: z.array(rule),
  presets: z.strictObject({ only_if: z.strictObject({ call: preset, put: preset }), confirm: preset }),
}))
const gateName = z.enum(['signal', 'only_if', 'confirm'])
const outcome = z.enum(['SIGNAL', 'ENTRY', 'BYPASSED', 'OUTSIDE_WINDOW', 'COOLING', 'ONLY_IF_FAILED', 'ONLY_IF_SKIPPED', 'NO_STRIKE', 'NO_GO_WAIT', 'NO_GO', 'INSUFFICIENT_DATA'])
const recorded = z.strictObject({ path: z.array(count), on: text, frame: FRAME, type: text, result: z.enum(['PASS', 'FAIL', 'SKIP', 'NOT_EVALUATED']), reason: text.nullable() })
const gate = contractSchema<PreviewGate>()(z.strictObject({ name: gateName, verdict: z.enum(['PASS', 'FAIL', 'SKIP']), recorded: z.array(recorded), note: text.nullable() }))
const sample = contractSchema<PreviewSample>()(z.strictObject({
  at: text, outcome, scanner: text, contract: text.nullable(), strike: text.nullable(), premium: text.nullable(), gates: z.array(gate),
}))
const tally = contractSchema<ConditionTally>()(z.strictObject({
  gate: gateName, path: z.array(count), type: text, on: text, frame: FRAME, pass: count, fail: count, skip: count, not_evaluated: count,
}))
const skipped = z.strictObject({ code: z.enum(['INSUFFICIENT_BARS', 'STALE', 'NO_BARS', 'NO_VALUE', 'NO_VOLUME', 'FRAME_NOT_BUILT', 'NOT_BUILT', 'RULE_UNSUPPORTED']), count })
export const PREVIEWED = contractSchema<StudioPreviewed>()(z.strictObject({
  engine: z.literal('REPLAY'), label: text, kind: z.enum(['SCANNER', 'STRATEGY']), draft_hash: text, sessions: count,
  synthetic_sessions: count, from: text, to: text,
  counts: z.array(z.strictObject({ key: z.enum(['moments', 'passed', 'cooled', 'fired', 'heard', ...outcome.options]), count })),
  samples: z.array(sample), samples_total: count, skipped: z.array(skipped), conditions: z.array(tally), notes: z.array(text),
  command_id: text,
}))
