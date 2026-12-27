// The recordings of the Studio, for the tests of the pages that will show it (M1-82, M1-83): what a
// page relies on stands in each answer and in each message of the topic.
import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import type { ArchiveImpact, DefinitionDetail, DefinitionRow, Definitions, StudioPreviewed, StudioTemplates } from '@/contract/types'
import { createReplay, readRecording } from '../tests/replay/replay'

const CALL = 'spx_oss_call_2m'
const BOTH = 'spx_oss_2m'
const DRAFTS = 'studio-drafts'
const IN_FORCE = 'studio-in-force-first-records-by-the-test'
const NOT_READABLE = 'studio-not-readable-first-records-by-the-test'

const APPLIED = 'studio-preview-and-apply'

const envelope = (body: object) => ({ command_id: 'a', idempotency_key: 'b', body })
const recorded = (name: string) =>
  readRecording(JSON.parse(readFileSync(new URL(`../tests/fixtures/${name}.json`, import.meta.url), 'utf8')))

/** After the sign-in, before which the engine answers nothing about the Studio. */
function signedIn(name: string) {
  const replay = createReplay(recorded(name))
  const read = (command: string, request: object) => {
    const reply = replay.call(command, request)
    if (reply === null) throw new Error(`${name} has no answer: ${replay.misses.join()}`)
    return reply
  }
  expect(replay.call('studio_definitions', {})).toBeNull()
  read('session_login', envelope({ password: 'typed by the page' }))
  const { definitions } = read('studio_definitions', {}).answer as Definitions
  const [first] = read('subscribe', { op: 'subscribe', topics: ['studio'] }).events
  expect(first).toMatchObject({ kind: 'snapshot', data: { definitions } })
  return { definitions, read }
}

/** What the topic told after the first state, whatever the command. */
const changes = (name: string) =>
  recorded(name).flatMap((it) => it.events as { topic: string; kind: string; data: Record<string, unknown> }[])
    .filter((it) => it.topic === 'studio' && it.kind === 'delta').map((it) => it.data)

const shown = (row: DefinitionRow) => `${row.id} ${row.state} ${row.problem?.reason_code ?? 'runs'}`

describe('the recordings of the Studio', () => {
  it('before the first draft: an empty list, and a strategy template that waits for its scanners', () => {
    const { definitions, read } = signedIn(DRAFTS)
    expect(definitions).toEqual([])
    const { templates } = read('studio_templates', {}).answer as StudioTemplates
    expect(templates.map((it) => it.definition)).toEqual([null, null, null, null, null])
    const refused = read('studio_create', envelope({ template: BOTH }))
    expect(refused.answer).toMatchObject({ reason_code: 'UNKNOWN_ID', evidence: { id: `${CALL}, spx_oss_put_2m` } })
    expect(refused.events).toEqual([])
  })

  it('a check that fails names every wrong field at once', () => {
    const rejected = changes(DRAFTS).filter((it) => it.state === 'REJECTED')
    expect(rejected).toHaveLength(1)
    expect(rejected[0]).toMatchObject({
      reason_code: 'CONFIG_VALIDATION_FAILED',
      evidence: { problems: [{ field: 'direction' }, { field: 'cooldown_seconds' }] },
    })
  })

  it('in force: a scanner that a strategy hears is not archived, and the topic says why', () => {
    const { definitions, read } = signedIn(IN_FORCE)
    expect(definitions.map(shown)).toEqual([`${BOTH} ACTIVE runs`, `${CALL} ACTIVE runs`, 'spx_oss_put_2m ACTIVE runs'])
    const impact = read('studio_archive_impact', { id: CALL }).answer as ArchiveImpact
    expect(impact.referenced_by.map((it) => it.id)).toEqual([BOTH])
    const { answer, events } = read('studio_archive', envelope({ id: CALL }))
    expect(answer).toMatchObject({ reason_code: 'DEFINITION_REFERENCED' })
    expect(events).toMatchObject([{ data: { id: CALL, state: 'REJECTED', reason_code: 'DEFINITION_REFERENCED' } }])
    const states = changes(IN_FORCE).filter((it) => it.id === BOTH).map((it) => it.state)
    expect(states).toEqual(['ACTIVE', 'VALIDATED', 'ACTIVE', 'PAUSED', 'REJECTED', 'ACTIVE', 'ARCHIVED'])
    const restore = changes(IN_FORCE).slice(-3).map((it) => it.reason_code)
    expect(restore).toEqual(['REAUTH_REQUIRED', 'SIGN_IN_REFUSED', null])
  })

  it('not readable: a body that is missing has its problem beside it, and the list says who waits', () => {
    const { definitions, read } = signedIn(NOT_READABLE)
    const wrong = 'ACTIVE CONFIG_VALIDATION_FAILED'
    expect(definitions.map(shown)).toEqual([`${BOTH} ${wrong}`, `${CALL} ${wrong}`, 'spx_oss_put_2m ACTIVE runs'])
    const { body, problem, versions } = read('studio_definition', { id: CALL }).answer as DefinitionDetail
    expect(versions).toHaveLength(1)
    for (const it of [{ body, problem }, ...versions]) {
      expect(it.body).toBeNull()
      expect(it.problem?.message).toMatch(/another version of the app/)
    }
  })

  it('a change of one that waits has the reason code alone, and the page asks for the row', () => {
    // The problem of the strategy names the scanner, so its row changes with the new name too.
    const reason_code = 'CONFIG_VALIDATION_FAILED'
    expect(changes(NOT_READABLE)).toMatchObject([{ id: CALL, state: 'RENAMED', reason_code }, { id: BOTH, state: 'ACTIVE', reason_code }])
    for (const change of [DRAFTS, IN_FORCE, NOT_READABLE].flatMap(changes)) expect(change).not.toHaveProperty('problem')
  })

  it('an apply takes the hash that the preview showed, and only the apply tells the topic', () => {
    const { read } = signedIn(APPLIED)
    const apply = (draft_hash: string) => envelope({ id: CALL, draft_hash, base_version: null })
    read('studio_create', envelope({ template: CALL }))
    expect(read('studio_apply', apply('0'.repeat(64))).answer).toMatchObject({ reason_code: 'PREVIEW_REQUIRED' })
    const { answer, events } = read('studio_preview', envelope({ id: CALL }))
    expect(events).toEqual([])
    const preview = answer as StudioPreviewed
    expect(preview).toMatchObject({ engine: 'REPLAY', kind: 'SCANNER', sessions: 1, synthetic_sessions: 1, samples_total: 5 })
    expect(preview.samples.map((it) => it.outcome)).toEqual(Array(5).fill('SIGNAL'))
    const applied = read('studio_apply', apply(preview.draft_hash))
    expect(applied.events).toMatchObject([{ data: { id: CALL, state: 'APPLIED', version: 2, config_version: 1, live_approved: null } }])
    read('studio_create', envelope({ template: 'spy_move_put_5m' }))
    const none = read('studio_preview', envelope({ id: 'spy_move_put_5m' }))
    expect(none.answer).toMatchObject({ reason_code: 'NO_SESSION_TO_REPLAY', evidence: { missing: ['SPY'] } })
    expect((read('studio_definitions', {}).answer as Definitions).definitions.map(shown)).toEqual([`${CALL} ACTIVE runs`, 'spy_move_put_5m DRAFT runs'])
  })
})
