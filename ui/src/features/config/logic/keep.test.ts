import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Answer, TopicEvent } from '@/data/bridge'
import type { ConfigEngine } from '@/data/configEngine'
import type { ConfigOutcome, ConfigSection, ConfigSnapshot } from '@/contract/types'
import { createKeep, isBusy, WAIT_MS } from './keep'

type Event = TopicEvent<ConfigSnapshot, ConfigOutcome>

/** A call whose answers the test gives, one by one. */
function held<T>() {
  const waiting: ((answer: Answer<T>) => void)[] = []
  const call = vi.fn(() => new Promise<Answer<T>>((resolve) => { waiting.push(resolve) }))
  const answer = async (a: Answer<T>, which = 0) => {
    const [resolve] = waiting.splice(which, 1)
    if (!resolve) throw new Error('no call waits')
    resolve(a)
    await vi.advanceTimersByTimeAsync(0)
  }
  return { call, answer }
}

const ok = <T>(data: T): Answer<T> => ({ kind: 'answer', data })
const broken: Answer<never> = { kind: 'bridge_error', message: 'ipc down' }
const no: Answer<never> = { kind: 'refused', refusal: { reason_code: 'UNKNOWN_ID', message: 'no such draft', evidence: {} } }
const holds = (value: ConfigSection['values'][string], version = 1): Answer<ConfigSection> => ok({ version, values: { 'backups.keep': value }, waiting: [] })
const snapshot: Event = { kind: 'snapshot', data: { version: 1, waiting: [] } }
// The apply of these tests is command `b`.
const applied = (version: number, command_id: string | null = 'b'): Event => ({ kind: 'delta', data: { state: 'APPLIED', command_id, version, applied_ts_ns: 1, waiting: [] } })
const rejected = (evidence: Record<string, unknown>, command_id: string | null = 'b'): Event => ({ kind: 'delta', data: { state: 'REJECTED', command_id, reason_code: 'CONFIG_VALIDATION_FAILED', evidence } })
const inForce = (...fields: string[]): Event => ({ kind: 'delta', data: { state: 'IN_FORCE', fields: fields.map((field) => ({ field, value: 30, version: 2 })) } })
const outOfBounds = rejected({ target: 'config', problems: [{ field: 'backups.keep', problem: '2 is outside the bounds 3 to 90' }] })
const busy: Event = { kind: 'delta', data: { state: 'REJECTED', command_id: 'b', reason_code: 'JOURNAL_BUSY', evidence: { operation: 'config.apply' } } }
const halted = { reason_code: 'HALTED_RESUME_REQUIRED', message: 'halted', evidence: {} }
const haltedOutcome: Event = { kind: 'delta', data: { state: 'REJECTED', command_id: 'b', reason_code: halted.reason_code, evidence: {} } }
const haltedReason = 'The engine has stopped taking changes. Quit the app and start it again; the value it shows then is the one that was saved. (HALTED_RESUME_REQUIRED)'

function engine() {
  const read = held<ConfigSection>()
  const saveDraft = held<{ draft_hash: string; command_id: string }>()
  const apply = held<{ command_id: string }>()
  const listeners: ((event: Event) => void)[] = []
  const log: string[] = []
  const ending = { done: Promise.resolve() }
  const port: ConfigEngine = {
    read: () => { log.push('read'); return read.call() },
    saveDraft: (value) => { log.push(`save ${String(value)}`); return saveDraft.call() },
    apply: (hash) => { log.push(`apply ${hash}`); return apply.call() },
    watch: (listener) => {
      log.push('watch')
      listeners.push(listener)
      return () => { log.push('unwatch'); return ending.done }
    },
  }
  const keep = createKeep(port)
  const push = async (event: Event, which = listeners.length - 1) => {
    listeners[which]?.(event)
    await vi.advanceTimersByTimeAsync(0)
  }
  return { keep, read, saveDraft, apply, push, log, ending, state: () => keep.get() }
}

/** The page is open, the topic is in step and the engine has said 14. */
async function open() {
  const e = engine()
  e.keep.attach()
  await e.read.answer(holds(14))
  await e.push(snapshot)
  await e.read.answer(holds(14))
  e.log.length = 0
  return e
}

/** `15` is saved and the apply is on its way. */
async function sent() {
  const e = await open()
  void e.keep.save('15')
  await e.saveDraft.answer(ok({ draft_hash: '9f1c', command_id: 'a' }))
  return e
}

/** The engine has accepted it, and its outcome is still to come. */
async function accepted() {
  const e = await sent()
  await e.apply.answer(ok({ command_id: 'b' }))
  return e
}

beforeEach(() => { vi.useFakeTimers() })
afterEach(() => { vi.useRealTimers() })

describe('the value', () => {
  it('is missing, not zero, until the engine answers', async () => {
    const e = engine()
    expect(e.state()).toEqual({ value: null, unread: null, lost: null, save: null })
    e.keep.attach()
    expect(e.log).toEqual(['watch', 'read'])
    expect(e.state().value).toBeNull()
    await e.read.answer(holds(20))
    expect(e.state().value).toBe(20)
  })

  it.each<[string, Answer<ConfigSection>, string]>([
    ['a refusal', no, 'no such draft (UNKNOWN_ID)'],
    ['a refusal of a stopped engine', { kind: 'refused', refusal: halted }, haltedReason],
    ['a bridge error', broken, 'ipc down'],
    ['an answer without the field', ok({ version: 1, values: {}, waiting: [] }), 'The engine’s answer holds no value for this setting.'],
    // Another kind of value is not turned into a number.
    ...[null, true, '20', ['20'], 20.5].map((value): [string, Answer<ConfigSection>, string] => [`an answer whose value is ${JSON.stringify(value)}`, holds(value), 'The engine’s answer holds no value for this setting.']),
  ])('is missing with the reason after %s, and the old value goes', async (_name, answer, reason) => {
    const e = await open()
    e.keep.attach()
    await e.read.answer(answer)
    expect(e.state()).toMatchObject({ value: null, unread: reason })
    e.keep.attach()
    await e.read.answer(holds(30))
    expect(e.state()).toMatchObject({ value: 30, unread: null })
  })

  it('takes backups.keep from the section, whatever else it holds and in whatever order', async () => {
    const e = engine()
    e.keep.attach()
    await e.read.answer(ok({ version: 1, values: { 'backups.daily': 3, 'backups.keep': 20 }, waiting: [] }))
    expect(e.state().value).toBe(20)
  })

  it('takes the answer of the last read only', async () => {
    const e = engine()
    e.keep.attach()
    await e.push(snapshot)
    await e.read.answer(holds(20), 1)
    await e.read.answer(holds(14), 0)
    expect(e.state().value).toBe(20)
  })

  it('is read again after a new snapshot', async () => {
    const e = await open()
    await e.push(snapshot)
    await e.read.answer(holds(21))
    expect(e.state().value).toBe(21)
  })

  it('goes at once when another change is applied, and is read again', async () => {
    const e = await open()
    await e.push(applied(7))
    expect(e.state()).toMatchObject({ value: null, save: null })
    await e.read.answer(holds(30))
    expect(e.state().value).toBe(30)
  })

  it('is left alone when another change is rejected', async () => {
    const e = await open()
    await e.push(outOfBounds)
    expect(e.log).toEqual([])
    expect(e.state()).toMatchObject({ value: 14, save: null })
  })

  it('is left alone when a waiting value of another setting takes effect', async () => {
    const e = await open()
    await e.push(inForce('market.option_bar_sessions'))
    expect(e.log).toEqual([])
    expect(e.state()).toEqual({ value: 14, unread: null, lost: null, save: null })
  })

  it('is read again when its own waiting value takes effect, among others', async () => {
    const e = await open()
    await e.push(inForce('market.option_bar_sessions', 'backups.keep'))
    expect(e.state().value).toBeNull()
    expect(e.log).toEqual(['read'])
    await e.read.answer(holds(30))
    expect(e.state()).toMatchObject({ value: 30, save: null })
  })

  it.each([
    ['stale', { kind: 'stale' } as const, 'Changes were missed on the way.'],
    ['a bridge error', broken as Event, 'ipc down'],
    ['a refusal', no as Event, 'no such draft (UNKNOWN_ID)'],
  ])('is marked as maybe old after %s on the topic, until a snapshot', async (_name, event, reason) => {
    const e = await open()
    await e.push(event)
    expect(e.state()).toMatchObject({ value: 14, lost: reason })
    await e.push(snapshot)
    expect(e.state().lost).toBeNull()
  })
})

describe('the topic', () => {
  it('is subscribed once, however often the page is opened', async () => {
    const e = engine()
    e.keep.attach()
    e.keep.attach()
    await e.push(snapshot)
    e.keep.attach()
    expect(e.log.filter((l) => l !== 'read')).toEqual(['watch'])
  })

  it('is subscribed again after a failure, the old subscription ended first', async () => {
    const e = engine()
    e.keep.attach()
    await e.push(broken)
    e.keep.attach()
    e.keep.attach()
    await vi.advanceTimersByTimeAsync(0)
    expect(e.log.filter((l) => l !== 'read')).toEqual(['watch', 'unwatch', 'watch'])
    e.keep.attach()
    await vi.advanceTimersByTimeAsync(0)
    expect(e.log.filter((l) => l !== 'read')).toEqual(['watch', 'unwatch', 'watch'])
  })

  it('is subscribed again only once the old subscription has ended', async () => {
    const e = await open()
    let end: () => void = () => undefined
    e.ending.done = new Promise<void>((resolve) => { end = resolve })
    await e.push(broken)
    e.keep.attach()
    await vi.advanceTimersByTimeAsync(0)
    expect(e.log.filter((l) => l !== 'read')).toEqual(['unwatch'])
    end()
    await vi.advanceTimersByTimeAsync(0)
    expect(e.log.filter((l) => l !== 'read')).toEqual(['unwatch', 'watch'])
  })

  it('is subscribed again after a refusal', async () => {
    const e = await open()
    await e.push(no)
    e.keep.attach()
    await vi.advanceTimersByTimeAsync(0)
    expect(e.log.filter((l) => l !== 'read')).toEqual(['unwatch', 'watch'])
  })

  it('is subscribed again by Try again after a stale topic, and heard again', async () => {
    const e = await open()
    await e.push({ kind: 'stale' })
    e.keep.attach()
    await vi.advanceTimersByTimeAsync(0)
    expect(e.log.filter((l) => l !== 'read')).toEqual(['unwatch', 'watch'])
    e.log.length = 0
    await e.push(applied(7))
    expect(e.log).toEqual(['read'])
  })

  it('is kept when a snapshot has followed the failure', async () => {
    const e = await open()
    await e.push(broken)
    await e.push(snapshot)
    e.keep.attach()
    await vi.advanceTimersByTimeAsync(0)
    expect(e.log.filter((l) => l !== 'read')).toEqual([])
  })

  it('is heard before anything is sent: without a snapshot nothing leaves', async () => {
    const e = engine()
    e.keep.attach()
    await e.keep.save('15')
    expect(e.log).toEqual(['watch', 'read'])
    expect(e.state().save).toEqual({ kind: 'unsent', sent: '15', reason: 'Nothing was sent: the connection to the engine is not ready. Save again in a moment, or press Try again if the row offers it.' })
  })

  it.each([['stale', { kind: 'stale' } as const], ['failed', broken]])('sends nothing while it is %s', async (_name, event) => {
    const e = await open()
    await e.push(event)
    await e.keep.save('15')
    expect(e.log).toEqual([])
    expect(e.state().save?.kind).toBe('unsent')
  })
})

describe('a save', () => {
  it.each(['', ' ', 'abc', '1.5', '1e1', '15x', '—', '99999999999999999999'])('sends nothing for “%s”', async (text) => {
    const e = await open()
    await e.keep.save(text)
    expect(e.log).toEqual([])
    expect(e.state().save).toEqual({ kind: 'unsent', sent: text, reason: `Nothing was sent: “${text}” is not a whole number.` })
  })

  it.each(['2', '-1', '0', '1000'])('sends %s as typed: the bounds are the engine’s', async (text) => {
    const e = await open()
    void e.keep.save(text)
    expect(e.log).toEqual([`save ${text}`])
  })

  it('passes the engine’s hash on, waits for the topic and shows applied only then', async () => {
    const e = await open()
    void e.keep.save('15')
    expect(e.state().save).toEqual({ kind: 'sending', sent: '15' })
    await e.saveDraft.answer(ok({ draft_hash: '9f1c', command_id: 'a' }))
    expect(e.log).toEqual(['save 15', 'apply 9f1c'])
    await e.apply.answer(ok({ command_id: 'b' }))
    expect(e.state()).toMatchObject({ value: 14 })
    expect(e.state().save).toEqual({ kind: 'waiting', sent: '15' })
    await e.push(applied(2))
    expect(e.state()).toMatchObject({ value: null, save: { kind: 'applied', version: 2, sent: '15' } })
    await e.read.answer(holds(15, 2))
    expect(e.state()).toMatchObject({ value: 15, save: { kind: 'applied' } })
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    expect(e.state().save?.kind).toBe('applied')
  })

  it('shows what the engine says it holds, not what was typed', async () => {
    const e = await accepted()
    await e.push(applied(2))
    await e.read.answer(holds(16, 2))
    expect(e.state().value).toBe(16)
  })

  it.each([
    ['applied', applied(2), { kind: 'applied', version: 2, sent: '15' }],
    ['rejected', outOfBounds, { kind: 'refused', reason: '2 is outside the bounds 3 to 90 (CONFIG_VALIDATION_FAILED)', sent: '15' }],
    ['halted', haltedOutcome, { kind: 'unconfirmed', reason: haltedReason, sent: '15' }],
  ])('takes its outcome %s that comes before the accepted answer once that answer names the command', async (_name, event, end) => {
    const e = await sent()
    await e.push(rejected({}, 'other'))
    await e.push(event)
    expect(e.state().save).toEqual({ kind: 'sending', sent: '15' })
    await e.apply.answer(ok({ command_id: 'b' }))
    expect(e.state().save).toEqual(end)
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    expect(e.state().save).toEqual(end)
  })

  // Another window or an update can change the settings while this save is on its way.
  it.each([['of another command', 'other'], ['that names no command', null]])('is not ended by an outcome %s, before or after the accepted answer', async (_name, id) => {
    const e = await sent()
    await e.push(applied(2, id))
    await e.push(rejected({}, id))
    expect(e.state().save).toEqual({ kind: 'sending', sent: '15' })
    await e.apply.answer(ok({ command_id: 'b' }))
    expect(e.state().save).toEqual({ kind: 'waiting', sent: '15' })
    e.log.length = 0
    await e.push(rejected({}, id))
    expect(e.log).toEqual([])
    // It has changed the value all the same.
    await e.push(applied(3, id))
    expect(e.log).toEqual(['read'])
    expect(e.state()).toMatchObject({ value: null, save: { kind: 'waiting', sent: '15' } })
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    await e.push(applied(4, id))
    expect(e.state().save?.kind).toBe('unconfirmed')
    await e.push(applied(5))
    expect(e.state().save).toEqual({ kind: 'applied', version: 5, sent: '15' })
  })

  it.each([
    ['its problems', outOfBounds, '2 is outside the bounds 3 to 90 (CONFIG_VALIDATION_FAILED)'],
    ['no problems it can read', rejected({ problems: 'x' }), 'Nothing was changed; try it again, and if it is refused again, quit the app and start it again. (CONFIG_VALIDATION_FAILED)'],
    ['an empty list', rejected({ problems: [] }), 'Nothing was changed; try it again, and if it is refused again, quit the app and start it again. (CONFIG_VALIDATION_FAILED)'],
    ['two problems', rejected({ problems: [{ problem: 'a' }, { problem: 'b' }] }), 'a; b (CONFIG_VALIDATION_FAILED)'],
    ['a full journal', busy,
      'This was not saved, because too much waits to be written at this moment. Nothing was changed. Try it again in a moment. (JOURNAL_BUSY)'],
  ])('shows a rejection with %s and keeps the engine’s value', async (_name, event, reason) => {
    const e = await sent()
    await e.apply.answer(ok({ command_id: 'b' }))
    await e.push(event)
    expect(e.state()).toMatchObject({ value: 14, save: { kind: 'refused', reason } })
    expect(e.log).toEqual(['save 15', 'apply 9f1c'])
  })

  // A value that takes effect answers no command, so it ends no save, whichever setting it is of.
  it.each([
    ['another setting', 'market.option_bar_sessions', applied(3), { kind: 'applied', version: 3, sent: '15' }],
    ['another setting', 'market.option_bar_sessions', outOfBounds, { kind: 'refused', reason: '2 is outside the bounds 3 to 90 (CONFIG_VALIDATION_FAILED)', sent: '15' }],
    ['the same setting', 'backups.keep', applied(3), { kind: 'applied', version: 3, sent: '15' }],
    ['the same setting', 'backups.keep', outOfBounds, { kind: 'refused', reason: '2 is outside the bounds 3 to 90 (CONFIG_VALIDATION_FAILED)', sent: '15' }],
  ])('waits on when a waiting value of %s (%s) takes effect, and its own outcome ends it', async (_name, field, own, end) => {
    const e = await sent()
    await e.push(inForce(field))
    expect(e.state().save).toEqual({ kind: 'sending', sent: '15' })
    await e.apply.answer(ok({ command_id: 'b' }))
    await e.push(inForce(field))
    expect(e.state().save).toEqual({ kind: 'waiting', sent: '15' })
    await e.push(own)
    expect(e.state().save).toEqual(end)
    await e.push(inForce(field))
    expect(e.state().save).toEqual(end)
  })

  it('shows a refused draft and applies nothing', async () => {
    const e = await open()
    void e.keep.save('15')
    await e.saveDraft.answer(no)
    expect(e.state().save).toEqual({ kind: 'refused', sent: '15', reason: 'no such draft (UNKNOWN_ID)' })
    expect(e.log).toEqual(['save 15'])
  })

  it('says to start again when the engine refuses the draft because it has stopped', async () => {
    const e = await open()
    void e.keep.save('15')
    await e.saveDraft.answer({ kind: 'refused', refusal: halted })
    expect(e.state().save).toEqual({ kind: 'refused', sent: '15', reason: haltedReason })
  })

  it('still says after a second click that the value after the start is the one that was saved', async () => {
    const e = await accepted()
    await e.push(haltedOutcome)
    void e.keep.save('16')
    await e.saveDraft.answer({ kind: 'refused', refusal: halted })
    expect(e.state().save).toEqual({ kind: 'refused', sent: '16', reason: haltedReason })
  })

  it('says to start again when the engine refuses the apply because it has stopped', async () => {
    const e = await sent()
    await e.apply.answer({ kind: 'refused', refusal: halted })
    expect(e.state().save).toEqual({ kind: 'refused', sent: '15', reason: haltedReason })
  })

  it('does not take HALTED on the topic for a refusal: the record may be stored', async () => {
    const e = await accepted()
    await e.push(haltedOutcome)
    expect(e.state().save).toEqual({ kind: 'unconfirmed', sent: '15', reason: haltedReason })
    expect(e.log).toEqual(['save 15', 'apply 9f1c', 'read'])
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    expect(e.state().save).toEqual({ kind: 'unconfirmed', sent: '15', reason: haltedReason })
    await e.push(applied(2, 'other'))
    expect(e.state().save).toEqual({ kind: 'unconfirmed', sent: '15', reason: haltedReason })
  })

  it('says saved when the engine finds after HALTED that the record was stored (10 §2)', async () => {
    const e = await accepted()
    await e.push(haltedOutcome)
    await e.push(applied(2))
    expect(e.state().save).toEqual({ kind: 'applied', sent: '15', version: 2 })
    await e.push(applied(3, 'other'))
    expect(e.state().save).toBeNull() // it has ended, so a later change is somebody else's
  })

  it('takes the last of its outcomes when they come before the answer', async () => {
    const e = await sent()
    await e.push(haltedOutcome)
    await e.push(applied(2))
    await e.apply.answer(ok({ command_id: 'b' }))
    expect(e.state().save).toEqual({ kind: 'applied', sent: '15', version: 2 })
  })

  it('leaves HALTED of an apply that is not its own alone', async () => {
    const e = await open()
    await e.push(haltedOutcome)
    expect(e.state().save).toBeNull()
    expect(e.log).toEqual([])
  })

  it('says nothing was applied when the draft does not reach the engine, and applies nothing', async () => {
    const e = await open()
    void e.keep.save('15')
    await e.saveDraft.answer(broken)
    expect(e.state().save).toEqual({ kind: 'unsent', sent: '15', reason: 'Nothing was applied: ipc down' })
    expect(e.log).toEqual(['save 15'])
  })

  it('shows a refused apply, also when an outcome of somebody else came first', async () => {
    const e = await sent()
    await e.push(applied(9))
    await e.apply.answer(no)
    expect(e.state().save).toEqual({ kind: 'refused', sent: '15', reason: 'no such draft (UNKNOWN_ID)' })
    await e.push(applied(10))
    expect(e.state().save).toBeNull()
  })

  it('is not confirmed, never saved or failed, when the apply breaks on the way', async () => {
    const e = await sent()
    await e.apply.answer(broken)
    expect(e.state().save).toEqual({ kind: 'unconfirmed', sent: '15', reason: 'ipc down' })
    expect(e.log).toContain('read')
    e.log.length = 0
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    expect(e.state().save).toEqual({ kind: 'unconfirmed', sent: '15', reason: 'ipc down' })
    expect(e.log).toEqual([])
    // Nobody knows the id of the apply, so this is somebody's change: the value is read again.
    await e.push(applied(2))
    expect(e.state()).toMatchObject({ value: null, save: null })
    expect(e.log).toEqual(['read'])
  })

  it('is over once the apply is refused: no wait runs on, and a later outcome is not its own', async () => {
    const e = await sent()
    await e.apply.answer(no)
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    expect(e.state().save?.kind).toBe('refused')
    await e.push(applied(9))
    expect(e.state().save).toBeNull()
  })

  it('shows a refusal of the apply that comes after it gave up waiting', async () => {
    const e = await sent()
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    await e.apply.answer(no)
    expect(e.state().save).toEqual({ kind: 'refused', sent: '15', reason: 'no such draft (UNKNOWN_ID)' })
  })

  it('is not confirmed by an outcome that came before the apply broke: nobody knows whose it is', async () => {
    const e = await sent()
    await e.push(applied(2))
    await e.apply.answer(broken)
    expect(e.state().save).toEqual({ kind: 'unconfirmed', sent: '15', reason: 'ipc down' })
  })

  it('is not confirmed when no outcome comes in time, and reads the value', async () => {
    const e = await sent()
    await e.apply.answer(ok({ command_id: 'b' }))
    await vi.advanceTimersByTimeAsync(WAIT_MS - 1)
    expect(e.state().save?.kind).toBe('waiting')
    await vi.advanceTimersByTimeAsync(1)
    expect(e.state().save).toEqual({ kind: 'unconfirmed', sent: '15', reason: 'The engine’s answer did not come in time.' })
    expect(e.log).toEqual(['save 15', 'apply 9f1c', 'read'])
  })

  it('takes a late outcome after it gave up waiting', async () => {
    const e = await sent()
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    await e.apply.answer(ok({ command_id: 'b' }))
    expect(e.state().save?.kind).toBe('unconfirmed')
    await e.push(outOfBounds)
    expect(e.state().save?.kind).toBe('refused')
  })

  it('never applies a draft whose answer came after it gave up waiting', async () => {
    const e = await open()
    void e.keep.save('15')
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    await e.saveDraft.answer(ok({ draft_hash: '9f1c', command_id: 'a' }))
    expect(e.log).toEqual(['save 15'])
    const notice = { kind: 'unsent', sent: '15', reason: 'Nothing was applied: the engine did not answer in time.' }
    expect(e.state().save).toEqual(notice)
    // Another command that is rejected changes nothing here, and one that is applied ends the notice.
    await e.push(outOfBounds)
    expect(e.state().save).toEqual(notice)
    await e.push(applied(2))
    expect(e.state().save).toBeNull()
  })

  it('never applies the draft of the first save when its answer comes during the second', async () => {
    const e = await open()
    void e.keep.save('15')
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    void e.keep.save('16')
    await e.saveDraft.answer(ok({ draft_hash: 'first', command_id: 'a' }), 0)
    expect(e.log).toEqual(['save 15', 'save 16'])
    expect(e.state().save).toEqual({ kind: 'sending', sent: '16' })
    await e.saveDraft.answer(ok({ draft_hash: 'second', command_id: 'b' }))
    expect(e.log).toEqual(['save 15', 'save 16', 'apply second'])
  })

  it('is one at a time', async () => {
    const e = await sent()
    await e.keep.save('16')
    await e.apply.answer(ok({ command_id: 'b' }))
    await e.keep.save('17')
    expect(e.log).toEqual(['save 15', 'apply 9f1c'])
    expect(e.state().save?.kind).toBe('waiting')
  })

  it('starts afresh: the late answer of an earlier apply changes nothing', async () => {
    const e = await sent()
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    void e.keep.save('16')
    await e.apply.answer(no)
    expect(e.state().save).toEqual({ kind: 'sending', sent: '16' })
    await e.push(applied(2))
    expect(e.state().save).toEqual({ kind: 'sending', sent: '16' })
    await e.saveDraft.answer(ok({ draft_hash: 'h2', command_id: 'c' }))
    await e.apply.answer(ok({ command_id: 'd' }))
    await e.push(applied(3, 'd'))
    expect(e.state().save).toEqual({ kind: 'applied', version: 3, sent: '16' })
  })

  it('gives each save its own full wait', async () => {
    const e = await accepted()
    await e.push(applied(2))
    await vi.advanceTimersByTimeAsync(WAIT_MS - 1)
    void e.keep.save('16')
    await vi.advanceTimersByTimeAsync(WAIT_MS - 1)
    expect(e.state().save?.kind).toBe('sending')
  })

  it('tells its readers, and can be put away only once it has ended', async () => {
    const e = await open()
    const told = vi.fn()
    const stop = e.keep.subscribe(told)
    void e.keep.save('15')
    expect(told).toHaveBeenCalledTimes(1)
    e.keep.dismiss()
    expect(e.state().save?.kind).toBe('sending')
    await e.saveDraft.answer(no)
    e.keep.dismiss()
    expect(e.state().save).toBeNull()
    stop()
    told.mockClear()
    void e.keep.save('15')
    expect(told).not.toHaveBeenCalled()
  })

  it('is busy while sending or waiting and at no other time', () => {
    expect([null, { kind: 'sending' }, { kind: 'waiting' }, { kind: 'refused', reason: '' }, { kind: 'unsent', reason: '' }].map((s) => isBusy(s as Parameters<typeof isBusy>[0])))
      .toEqual([false, true, true, false, false])
  })
})
