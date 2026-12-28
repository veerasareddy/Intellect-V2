import { afterEach, describe, expect, it, vi } from 'vitest'
import type { ConfigChecked, ConfigField, ConfigOutcome, ConfigSnapshot } from '@/contract/types'
import type { Answer, TopicEvent } from '@/data/bridge'
import type { ConfigEngine } from '@/data/config/engine'
import { createConfig } from './store'
import { WAIT_MS } from './settle'
const field = (id: string, section: string, extra: Partial<ConfigField> = {}): ConfigField => ({
  id, entry: id, items: [], section, label: id, help: 'h', level: 'basic', unit: null, factor: '1', type: 'int', min: 1, max: 99, default: 5, choices: [], zone: null, scope: 'global', activation: 'HOT', ui_widget: 'number', ...extra,
})
const pct = field('shield.day.hard_stop_pct', 'Shields', { factor: '100', type: 'pct', min: '0.01', max: '0.99', default: '0.6', ui_widget: 'percent' })
const schema = { labels: {}, fields: [field('backups.keep', 'Updates & Backups'), field('risk.max_open_positions', 'Risk Rails'), pct] }
const sections: Record<string, Record<string, string | number>> = { 'Updates & Backups': { 'backups.keep': 20 }, 'Risk Rails': { 'risk.max_open_positions': 5 }, Shields: { 'shield.day.hard_stop_pct': '0.600000' } }
const answer = <T,>(data: T): Answer<T> => ({ kind: 'answer', data })
const checked = (extra: Partial<ConfigChecked> = {}): ConfigChecked => ({ command_id: 'k', base: 3, draft_hash: 'h1', valid: true, left_out: [], strategies: [], fields: [{ field: 'backups.keep', old: 20, new: 15, problem: null, takes_effect: 'NOW', reauth: null }], ...extra })
function fake(over: Partial<ConfigEngine> = {}) {
  let listener: (event: TopicEvent<ConfigSnapshot, ConfigOutcome>) => void = () => undefined
  const log = { watched: 0, stopped: 0, sections: 0, schemas: 0 }
  const engine: ConfigEngine = {
    status: () => Promise.resolve(answer({ data_state: 'READY' })),
    schema: () => { log.schemas += 1; return Promise.resolve(answer(schema)) },
    section: (name) => { log.sections += 1; return Promise.resolve(answer({ version: 3, values: sections[name] ?? {}, waiting: [] })) },
    saveDraft: () => Promise.resolve(answer({ command_id: 'd', draft_hash: 'h1' })),
    check: () => Promise.resolve(answer(checked())),
    checkRollback: () => Promise.resolve(answer(checked({ draft_hash: null }))),
    apply: () => Promise.resolve(answer({ command_id: 'c1' })),
    rollback: () => Promise.resolve(answer({ command_id: 'c2' })),
    versions: () => Promise.resolve(answer({ versions: [] })),
    export: () => Promise.resolve(answer({ bundle: '{}' })),
    import: () => Promise.resolve(answer({ command_id: 'd', draft_hash: 'h2' })),
    watch: (told) => { log.watched += 1; listener = told; return () => { log.stopped += 1; return Promise.resolve() } },
    ...over,
  }
  const config = createConfig(engine)
  return { config, engine, log, hear: (event: TopicEvent<ConfigSnapshot, ConfigOutcome>) => { listener(event) } }
}
const settled = (): Promise<void> => new Promise((resolve) => { setTimeout(resolve, 0) })
const applied = (id: string | null, version = 4): ConfigOutcome => ({ state: 'APPLIED', command_id: id, version, applied_ts_ns: 1, waiting: [] })
afterEach(() => { vi.useRealTimers() })
describe('what the page reads', () => {
  it('reads the manifest once, then each section, and follows the topic once however often the page is shown', async () => {
    const { config, log } = fake()
    config.attach(); config.attach()
    await vi.waitFor(() => { expect(config.get().version).toBe(3) })
    expect(config.get().values).toEqual({ 'backups.keep': 20, 'risk.max_open_positions': 5, 'shield.day.hard_stop_pct': '0.600000' })
    expect(log.watched).toBe(1)
    await vi.waitFor(() => { expect(config.get().played).toBe(false) })
    expect(log.schemas).toBe(1)
  })
  it('says a played day is loaded when the engine does, and not whether it does not know', async () => {
    const day = fake({ status: () => Promise.resolve(answer({ data_state: 'READY', session: { session: 's', kind: 'SYNTHETIC' } })) })
    day.config.attach()
    await vi.waitFor(() => { expect(day.config.get().played).toBe(true) })
    const unknown = fake({ status: () => Promise.resolve({ kind: 'bridge_error', message: 'x' }) })
    unknown.config.attach()
    await vi.waitFor(() => { expect(unknown.config.get().version).toBe(3) })
    expect(unknown.config.get().played).toBeNull()
  })
  it('reads again when the sections name different versions, and gives up with the reason', async () => {
    const { config } = fake({ section: (name) => Promise.resolve(answer({ version: name === 'Shields' ? 4 : 3, values: sections[name] ?? {}, waiting: [] })) })
    config.attach()
    await vi.waitFor(() => { expect(config.get().unread).toBe('The sections changed while they were read.') })
    expect(config.get().version).toBeNull()
  })
  it('says why when the engine refuses to answer', async () => {
    const { config } = fake({ section: () => Promise.resolve({ kind: 'refused', refusal: { reason_code: 'NOT_LOGGED_IN', message: 'No session.', evidence: {} } }) })
    config.attach()
    await vi.waitFor(() => { expect(config.get().unread).toBe('No session. (NOT_LOGGED_IN)') })
  })
  it('reads again after an applied version and a value that took effect, not after a rejected one', async () => {
    const { config, hear, log } = fake()
    config.attach()
    await vi.waitFor(() => { expect(config.get().version).toBe(3) })
    const before = log.sections
    hear({ kind: 'delta', data: { state: 'REJECTED', command_id: 'x', reason_code: 'CONFIG_VALIDATION_FAILED', evidence: {} } })
    expect(log.sections).toBe(before)
    hear({ kind: 'delta', data: applied('x') })
    await vi.waitFor(() => { expect(log.sections).toBe(before + 3) })
    hear({ kind: 'delta', data: { state: 'IN_FORCE', fields: [] } })
    await vi.waitFor(() => { expect(log.sections).toBe(before + 6) })
  })
  it('keeps what was typed while the page is left, and says when the values may be old', () => {
    const { config, hear } = fake()
    config.attach()
    config.setEdits({ 'backups.keep': '15' })
    expect(config.get().edits).toEqual({ 'backups.keep': '15' })
    hear({ kind: 'stale' })
    expect(config.get().lost).toBe('Changes were missed on the way.')
    hear({ kind: 'snapshot', data: { version: 3, waiting: [] } })
    expect(config.get().lost).toBeNull()
    hear({ kind: 'refused', refusal: { reason_code: 'NOT_LOGGED_IN', message: 'No session.', evidence: {} } })
    expect(config.get().lost).toBe('No session. (NOT_LOGGED_IN)')
  })
  it('follows the topic anew after it failed, and lets it go with the session', () => {
    const { config, hear, log } = fake()
    config.attach()
    hear({ kind: 'bridge_error', message: 'x' })
    config.attach()
    expect(log.watched).toBe(2)
    expect(log.stopped).toBe(1)
    config.end()
    expect(log.stopped).toBe(2)
  })
})
describe('a change that is checked', () => {
  const loaded = async (over: Partial<ConfigEngine> = {}) => {
    const f = fake(over)
    f.config.attach()
    await vi.waitFor(() => { expect(f.config.get().version).toBe(3) })
    return f
  }
  it('sends what was typed in the unit the engine stores, saves the draft, and asks the check for it', async () => {
    const saved: unknown[] = []
    const { config } = await loaded({ saveDraft: (values) => { saved.push(values); return Promise.resolve(answer({ command_id: 'd', draft_hash: 'h1' })) } })
    const step = await config.edits({ 'shield.day.hard_stop_pct': '25', 'backups.keep': '15', 'no.such': '1' })
    expect(saved).toEqual([{ 'shield.day.hard_stop_pct': '0.25', 'backups.keep': 15 }])
    expect(step).toMatchObject({ ok: true, data: { kind: 'edits', title: 'Review & save', correct: null, checked: { base: 3 } } })
  })
  it('does not check or save while the values may be old', async () => {
    const { config, hear } = await loaded()
    hear({ kind: 'stale' })
    for (const step of [await config.edits({}), await config.rollback(2), await config.bundle('{}')]) expect(step).toMatchObject({ ok: false, text: expect.stringContaining('may be old') as string })
  })
  it('refuses a check against another version than the page holds, and reads again', async () => {
    const { config, log } = await loaded({ check: () => Promise.resolve(answer(checked({ base: 4 }))) })
    const before = log.sections
    expect(await config.edits({ 'backups.keep': '15' })).toMatchObject({ ok: false, text: expect.stringContaining('changed while you looked') as string })
    await vi.waitFor(() => { expect(log.sections).toBeGreaterThan(before) })
  })
  it('says why the engine refused the draft or the check', async () => {
    const refused = { kind: 'refused', refusal: { reason_code: 'SESSION_LOADED', message: 'A day is loaded.', evidence: {} } } as const
    const a = await loaded({ saveDraft: () => Promise.resolve(refused) })
    expect(await a.config.edits({ 'backups.keep': '15' })).toEqual({ ok: false, text: 'A day is loaded. (SESSION_LOADED)' })
    const b = await loaded({ check: () => Promise.resolve(refused) })
    expect(await b.config.edits({ 'backups.keep': '15' })).toEqual({ ok: false, text: 'A day is loaded. (SESSION_LOADED)' })
  })
  it('checks a restore with the corrections, and can check it again with others', async () => {
    const asked: unknown[] = []
    const { config } = await loaded({ checkRollback: (version, values) => { asked.push([version, values]); return Promise.resolve(answer(checked({ draft_hash: null }))) } })
    const step = await config.rollback(2)
    if (!step.ok || step.data.correct === null) throw new Error('a restore can be corrected')
    expect(step.data).toMatchObject({ kind: 'restore', title: 'Restore version 2' })
    await step.data.correct({ 'backups.keep': 10 })
    expect(asked).toEqual([[2, {}], [2, { 'backups.keep': 10 }]])
  })
  it('reads a bundle as a draft and checks it, and can check it again with corrections', async () => {
    const imported: unknown[] = []
    const { config } = await loaded({ import: (text, values) => { imported.push([text, values]); return Promise.resolve(answer({ command_id: 'd', draft_hash: 'h2' })) } })
    const step = await config.bundle('{"b":1}')
    if (!step.ok || step.data.correct === null) throw new Error('an import can be corrected')
    expect(step.data.kind).toBe('import')
    await step.data.correct({ 'backups.keep': 10 })
    expect(imported).toEqual([['{"b":1}', {}], ['{"b":1}', { 'backups.keep': 10 }]])
  })
  it('gives the bundle for the file with the version it holds', async () => {
    const { config } = await loaded()
    expect(await config.exported()).toEqual({ ok: true, data: { text: '{}', version: 3 } })
  })
})
describe('a change that is sent', () => {
  const sent = async (over: Partial<ConfigEngine> = {}) => {
    const f = fake(over)
    f.config.attach()
    await vi.waitFor(() => { expect(f.config.get().version).toBe(3) })
    const step = await f.config.edits({ 'backups.keep': '15' })
    if (!step.ok) throw new Error(step.text)
    return { ...f, prepared: step.data }
  }
  it('is applied when the topic says so with the id of its own command, with the password where it is given', async () => {
    const passwords: unknown[] = []
    const { prepared, hear } = await sent({ apply: (hash, password) => { passwords.push([hash, password]); return Promise.resolve(answer({ command_id: 'c1' })) } })
    const done = prepared.commit('secret')
    await vi.waitFor(() => { expect(passwords).toEqual([['h1', 'secret']]) })
    hear({ kind: 'delta', data: applied('someone-else', 9) })
    hear({ kind: 'delta', data: applied('c1', 4) })
    expect(await done).toEqual({ kind: 'applied', version: 4, waiting: [] })
  })
  it('takes an outcome that came before the answer for its own', async () => {
    let hear: (event: TopicEvent<ConfigSnapshot, ConfigOutcome>) => void = () => undefined
    const f = await sent({ apply: () => { hear({ kind: 'delta', data: applied('c1', 4) }); return Promise.resolve(answer({ command_id: 'c1' })) } })
    hear = f.hear
    hear({ kind: 'delta', data: applied('c1', 4) })
    expect(await f.prepared.commit(null)).toMatchObject({ kind: 'applied', version: 4 })
  })
  it('names each field of a rejection with its reason, and says in words what a code with none means', async () => {
    const { prepared, hear } = await sent()
    const done = prepared.commit(null)
    await settled()
    const evidence = { target: 'config', problems: [{ field: 'backups.keep', problem: '2 is outside the bounds 3 to 90' }] }
    hear({ kind: 'delta', data: { state: 'REJECTED', command_id: 'c1', reason_code: 'CONFIG_VALIDATION_FAILED', evidence } })
    expect(await done).toEqual({ kind: 'rejected', text: '2 is outside the bounds 3 to 90 (CONFIG_VALIDATION_FAILED)', problems: { 'backups.keep': '2 is outside the bounds 3 to 90' } })
    const busy = await sent()
    const second = busy.prepared.commit(null)
    await settled()
    busy.hear({ kind: 'delta', data: { state: 'REJECTED', command_id: 'c1', reason_code: 'JOURNAL_BUSY', evidence: {} } })
    expect(await second).toMatchObject({ kind: 'rejected', text: expect.stringContaining('Try it again in a moment') as string, problems: {} })
  })
  it('is not called refused or saved when the record may be stored: HALTED says that it is not confirmed', async () => {
    const { prepared, hear } = await sent()
    const done = prepared.commit(null)
    await settled()
    hear({ kind: 'delta', data: { state: 'REJECTED', command_id: 'c1', reason_code: 'HALTED_RESUME_REQUIRED', evidence: {} } })
    expect(await done).toMatchObject({ kind: 'unconfirmed', text: expect.stringContaining('Quit the app') as string })
  })
  it('says that it is not confirmed when no outcome comes, and refused when the engine does not accept it', async () => {
    vi.useFakeTimers()
    const { prepared } = await sent()
    const done = prepared.commit(null)
    await vi.advanceTimersByTimeAsync(WAIT_MS + 1)
    expect(await done).toMatchObject({ kind: 'unconfirmed', text: expect.stringContaining('not confirmed') as string })
    vi.useRealTimers()
    const refusing = await sent({ apply: () => Promise.resolve({ kind: 'refused', refusal: { reason_code: 'REAUTH_REQUIRED', message: 'Password needed.', evidence: {} } }) })
    expect(await refusing.prepared.commit(null)).toEqual({ kind: 'refused', text: 'Password needed. (REAUTH_REQUIRED)' })
    const lost = await sent({ apply: () => Promise.resolve({ kind: 'bridge_error', message: 'link' }) })
    expect(await lost.prepared.commit(null)).toMatchObject({ kind: 'unconfirmed', text: expect.stringContaining('not known whether') as string })
  })
})
