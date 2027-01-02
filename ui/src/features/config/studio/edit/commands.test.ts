// The steps of a draft: each says what the engine said, and is done only at its word.
import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import type { Answer, TopicEvent } from '@/data/bridge'
import type { StudioEngine } from '@/data/studioEngine'
import type { DefinitionRow, Definitions, StudioChange, StudioPreviewed } from '@/contract/types'
import { createStudio } from '../list/logic/store'
import { apply, baseOf, check, preview, problemsOf, save } from './commands'
const row = (state: DefinitionRow['state'], draft: number | null = 2): DefinitionRow => ({
  id: 'sc_a', kind: 'SCANNER', name: 'A', state, version: 4, draft_version: draft, live_approved: null, open_trades: null, sentence: 's', problem: null,
})
const accepted: Answer<{ command_id: string }> = { kind: 'answer', data: { command_id: 'c' } }
/** An engine that accepts every step and tells what the test gives it on the topic. */
function engine() {
  const sent: unknown[][] = []
  let tell: (event: TopicEvent<Definitions, StudioChange>) => void = () => undefined
  const took = (...words: unknown[]) => { sent.push(words); return Promise.resolve(accepted) }
  const never = () => new Promise<never>(() => undefined)
  const fake: StudioEngine = {
    list: () => Promise.resolve({ kind: 'answer', data: { definitions: [] } }),
    detail: never, templates: never, impact: never, create: never, duplicate: never, rename: never, pause: never, resume: never, archive: never, restore: never, catalogue: never,
    saveDraft: (draft) => took('save', draft.base_version),
    validate: (id, draft) => took('validate', id, draft),
    apply: (id, hash, base) => took('apply', id, hash, base),
    preview: (id) => { sent.push(['preview', id]); return Promise.resolve({ kind: 'answer', data: { draft_hash: 'h' } as StudioPreviewed }) },
    watch: (listener) => { tell = listener; return () => Promise.resolve() },
  }
  const studio = createStudio(fake)
  studio.attach()
  tell({ kind: 'snapshot', data: { definitions: [] } })
  const turn = () => new Promise((resolve) => { setTimeout(resolve, 0) })
  return { studio, sent, turn, say: (data: StudioChange) => { tell({ kind: 'delta', data }) } }
}
const told = { id: 'sc_a', kind: 'SCANNER', name: 'A', version: 2 } as const
const validated: StudioChange = { ...told, state: 'VALIDATED', draft_version: 2, warmup_bars: { sc_a: 22 }, slot_use: null, draft_hash: 'h' }
/** The one refusal of a check in the engine's recording. */
const REJECTED = (JSON.parse(readFileSync(new URL('../../../../../tests/fixtures/studio-drafts.json', import.meta.url), 'utf8')) as { exchanges: { events: { data: StudioChange }[] }[] })
  .exchanges.flatMap((one) => one.events.map((event) => event.data)).find((data) => data.state === 'REJECTED')
describe('the steps of a draft', () => {
  it('changes what is in force when there is one, and nothing applied when there is none', () => {
    expect(baseOf(row('ACTIVE'))).toBe(4)
    expect(baseOf(row('PAUSED'))).toBe(4)
    expect(baseOf(row('DRAFT'))).toBeNull()
  })
  it('saves on the version in force', async () => {
    const { studio, sent } = engine()
    const done = await save(studio, row('ACTIVE'), { kind: 'SCANNER' } as never)
    expect(sent).toEqual([['save', 4]])
    expect(done?.ok).toBe(true)
  })
  it('checks the draft the row shows, and is done only when the topic says it was checked', async () => {
    const { studio, sent, turn, say } = engine()
    let checked: unknown = null
    void check(studio, row('DRAFT')).then((it) => { checked = it })
    await turn()
    expect(sent).toEqual([['validate', 'sc_a', 2]])
    expect(checked).toBeNull()
    say(validated)
    await turn()
    expect(checked).toEqual({ ok: true, change: validated })
  })
  it('names every problem of a check that is refused, in the engine’s words', async () => {
    expect(REJECTED).toBeDefined()
    const { studio, turn, say } = engine()
    const checking = check(studio, row('DRAFT'))
    await turn()
    if (REJECTED !== undefined) say({ ...REJECTED, id: 'sc_a' })
    expect(await checking).toEqual({ ok: false, problems: ['direction: It has no value yet. Give it one', 'cooldown_seconds: 0 is outside the bounds 10 to 3600'] })
    expect(problemsOf(undefined)).toEqual([])
  })
  it('sends no check while no draft waits', async () => {
    const { studio, sent } = engine()
    expect(await check(studio, row('ACTIVE', null))).toBeNull()
    expect(sent).toEqual([])
  })
  it('gives the preview as the engine answered it', async () => {
    const { studio, sent } = engine()
    expect(await preview(studio, row('DRAFT'))).toEqual({ draft_hash: 'h' })
    expect(sent).toEqual([['preview', 'sc_a']])
  })
  it('applies the previewed hash, and gives the version only when the topic says it is applied', async () => {
    const { studio, sent, turn, say } = engine()
    let applied: unknown = 'waiting'
    void apply(studio, row('ACTIVE'), 'h').then((it) => { applied = it })
    await turn()
    expect(sent).toEqual([['apply', 'sc_a', 'h', 4]])
    expect(applied).toBe('waiting')
    say({ ...told, state: 'APPLIED', version: 5, config_version: 9, live_approved: false })
    await turn()
    expect(applied).toMatchObject({ state: 'APPLIED', version: 5, config_version: 9 })
  })
})
