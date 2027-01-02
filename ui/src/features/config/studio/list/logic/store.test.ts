// The store of the list: what it holds changes by the engine's word alone.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Answer, TopicEvent } from '@/data/bridge'
import type { StudioEngine } from '@/data/studioEngine'
import type { DefinitionRow, Definitions, StudioChange } from '@/contract/types'
import { archive, create, duplicate, rename, restore, toggle } from './actions'
import { createStudio, LINK_LOST, NEW, NO_ANSWER, NOT_CONFIRMED, READ_AGAIN_MS, WAIT_MS, type Studio } from './store'

const row = (id: string, state: DefinitionRow['state'], name = id): DefinitionRow => ({
  id, kind: 'SCANNER', name, state, version: 2, draft_version: null, live_approved: null, open_trades: null, sentence: 's', problem: null,
})

interface Later<T> { readonly promise: Promise<T>; readonly give: (value: T) => void }
function later<T>(): Later<T> {
  let give: (value: T) => void = () => undefined
  const promise = new Promise<T>((resolve) => { give = resolve })
  return { promise, give }
}

const answer = <T>(data: T): Answer<T> => ({ kind: 'answer', data })
const accepted = answer({ command_id: 'c' })
const refused: Answer<never> = { kind: 'refused', refusal: { reason_code: 'SESSION_LOADED', message: 'A sample day is loaded.', evidence: {} } }
const lostCall: Answer<never> = { kind: 'bridge_error', message: 'The call studio_pause failed: x' }

/** An engine whose every answer the test gives, in the order it chooses. */
function engine() {
  const sent: string[] = []
  const commands: Later<Answer<unknown>>[] = []
  const reads: Later<Answer<Definitions>>[] = []
  let tell: (event: TopicEvent<Definitions, StudioChange>) => void = () => undefined
  let watching = 0
  const command = (...words: unknown[]) => {
    sent.push(words.join(' '))
    const next = later<Answer<unknown>>()
    commands.push(next)
    return next.promise as Promise<never>
  }
  const fake: StudioEngine = {
    list: () => { const next = later<Answer<Definitions>>(); reads.push(next); return next.promise },
    detail: () => command('detail'), templates: () => command('templates'), impact: () => command('impact'),
    create: (what) => command('create', JSON.stringify(what)), duplicate: (id) => command('duplicate', id),
    rename: (id, name) => command('rename', id, name), pause: (id, version) => command('pause', id, version),
    resume: (id, version) => command('resume', id, version), archive: (id) => command('archive', id),
    restore: (id, password) => command('restore', id, password),
    catalogue: () => command('catalogue'), saveDraft: (draft) => command('save', draft.id, draft.base_version),
    validate: (id, draft) => command('validate', id, draft), preview: (id) => command('preview', id),
    apply: (id, hash, base) => command('apply', id, hash, base),
    watch: (listener) => { tell = listener; watching += 1; return () => { watching -= 1; return Promise.resolve() } },
  }
  const turn = () => vi.advanceTimersByTimeAsync(0)
  return {
    fake, sent,
    watching: () => watching,
    snapshot: async (...rows: DefinitionRow[]) => { tell({ kind: 'snapshot', data: { definitions: rows } }); await turn() },
    delta: async (id: string, state: string, more: object = {}) => {
      tell({ kind: 'delta', data: { id, state, kind: 'SCANNER', name: id, version: 2, ...more } as StudioChange })
      await turn()
    },
    say: async (event: TopicEvent<Definitions, StudioChange>) => { tell(event); await turn() },
    answers: async (n: number, value: Answer<unknown>) => { commands[n]?.give(value); await turn() },
    /** Answers every read that waits, with these rows. */
    reads: async (...rows: DefinitionRow[]) => { reads.splice(0).forEach((read) => { read.give(answer({ definitions: rows })) }); await turn() },
    waitingReads: () => reads,
    turn,
  }
}

async function shown(...rows: DefinitionRow[]) {
  const e = engine()
  const studio = createStudio(e.fake)
  studio.attach()
  await e.snapshot(...rows)
  /** The newest result, with what it was for. */
  const result = () => {
    const [newest] = [...studio.get().results].reverse()
    return newest === undefined ? null : { id: newest[0], ...newest[1] }
  }
  return { e, studio, states: () => studio.get().rows?.map((r) => r.state), result, busy: () => [...studio.get().busy] }
}

beforeEach(() => { vi.useFakeTimers() })
afterEach(() => { vi.useRealTimers() })

describe('the rows', () => {
  it('has none before the engine gives them', () => {
    const studio = createStudio(engine().fake)
    studio.attach()
    expect(studio.get()).toMatchObject({ rows: null, lost: null, unread: null })
    expect(studio.get().results.size).toBe(0)
  })

  it('takes the snapshot and reads the list again after a delta, whatever the delta says', async () => {
    const { e, states } = await shown(row('a', 'PAUSED'))
    await e.delta('a', 'ACTIVE', { draft_version: null })
    expect(states()).toEqual(['PAUSED'])
    await e.reads(row('a', 'ACTIVE'))
    expect(states()).toEqual(['ACTIVE'])
  })

  it('counts only the last read, and a snapshot is newer than a read on its way', async () => {
    const { e, states } = await shown(row('a', 'PAUSED'))
    await e.delta('a', 'ACTIVE')
    await e.delta('a', 'PAUSED')
    const [first, second] = e.waitingReads()
    second?.give(answer({ definitions: [row('a', 'DRAFT')] }))
    first?.give(answer({ definitions: [row('a', 'ACTIVE')] }))
    await e.turn()
    expect(states()).toEqual(['DRAFT'])
    await e.delta('a', 'ACTIVE')
    await e.snapshot(row('a', 'ARCHIVED'))
    await e.reads(row('a', 'ACTIVE'))
    expect(states()).toEqual(['ARCHIVED'])
  })

  it('says that the list may be old until a snapshot, not until a read', async () => {
    const { e, studio } = await shown(row('a', 'PAUSED'))
    await e.say({ kind: 'stale' })
    expect(studio.get().lost).toBe('Changes were missed on the way.')
    await e.delta('a', 'PAUSED')
    await e.reads(row('a', 'PAUSED'))
    expect(studio.get().lost).not.toBeNull()
    await e.snapshot(row('a', 'PAUSED'))
    expect(studio.get().lost).toBeNull()
  })

  it('says why a read gave nothing and keeps the rows', async () => {
    const { e, studio, states } = await shown(row('a', 'PAUSED'))
    await e.delta('a', 'PAUSED')
    e.waitingReads().splice(0)[0]?.give(refused)
    await e.turn()
    expect(studio.get().unread).toBe('A sample day is loaded.')
    expect(states()).toEqual(['PAUSED'])
  })

  it('subscribes anew after a failed topic, at the next showing and on Try again, and ends with the session', async () => {
    const { e, studio } = await shown()
    studio.attach()
    expect(e.watching()).toBe(1)
    await e.say(refused)
    expect(studio.get().lost).toBe('A sample day is loaded.')
    studio.attach()
    await e.turn()
    expect(e.watching()).toBe(1)
    studio.retry()
    await e.turn()
    expect(e.watching()).toBe(1)
    studio.end()
    expect(e.watching()).toBe(0)
  })
})

describe('a command', () => {
  it('pauses only when the engine says so, and takes no second press before the row is read', async () => {
    const { e, studio, states, result, busy } = await shown(row('a', 'ACTIVE'))
    void toggle(studio, row('a', 'ACTIVE'))
    void toggle(studio, row('a', 'ACTIVE'))
    expect(e.sent).toEqual(['pause a 2'])
    expect(busy()).toEqual(['a'])
    expect(states()).toEqual(['ACTIVE'])
    await e.answers(0, accepted)
    expect(result()).toBeNull()
    expect(busy()).toEqual(['a'])
    await e.delta('a', 'PAUSED')
    expect(busy()).toEqual(['a'])
    void toggle(studio, row('a', 'ACTIVE'))
    expect(e.sent).toHaveLength(1)
    await e.reads(row('a', 'PAUSED'))
    expect(states()).toEqual(['PAUSED'])
    expect(busy()).toEqual([])
    expect(result()).toEqual({ id: 'a', ok: true, text: 'Paused.' })
  })

  it('takes a delta that came before the answer', async () => {
    const { e, studio, result } = await shown(row('a', 'ACTIVE'))
    void toggle(studio, row('a', 'ACTIVE'))
    await e.delta('a', 'PAUSED')
    expect(result()).toBeNull()
    await e.answers(0, accepted)
    await e.reads(row('a', 'PAUSED'))
    expect(result()?.text).toBe('Paused.')
  })

  it('cannot make a paused strategy active by the page alone: refused, it stays paused', async () => {
    const { e, studio, states, result } = await shown(row('a', 'PAUSED'))
    void toggle(studio, row('a', 'PAUSED'))
    expect(e.sent).toEqual(['resume a 2'])
    expect(states()).toEqual(['PAUSED'])
    await e.answers(0, refused)
    await e.reads(row('a', 'PAUSED'))
    expect(states()).toEqual(['PAUSED'])
    expect(result()).toEqual({ id: 'a', ok: false, text: 'A sample day is loaded.' })
  })

  it('cannot make it active either when the answer is yes and the engine never tells it', async () => {
    const { e, studio, states, result, busy } = await shown(row('a', 'PAUSED'))
    void toggle(studio, row('a', 'PAUSED'))
    await e.answers(0, accepted)
    await vi.advanceTimersByTimeAsync(WAIT_MS - 1)
    expect(busy()).toEqual(['a'])
    expect(result()).toBeNull()
    await vi.advanceTimersByTimeAsync(1)
    await e.reads(row('a', 'PAUSED'))
    expect(result()).toEqual({ id: 'a', ok: false, text: NOT_CONFIRMED })
    expect(busy()).toEqual([])
    expect(states()).toEqual(['PAUSED'])
  })

  it('gives up after the limit when no answer comes, and lets a late one say nothing', async () => {
    const { e, studio, result, busy } = await shown(row('a', 'PAUSED'))
    void toggle(studio, row('a', 'PAUSED'))
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    expect(busy()).toEqual([])
    await e.reads(row('a', 'PAUSED'))
    void toggle(studio, row('a', 'PAUSED'))
    await e.answers(0, refused)
    expect(result()).toBeNull()
    expect(busy()).toEqual(['a'])
  })

  it('says in its own words that no readable answer came', async () => {
    const { e, studio, result } = await shown(row('a', 'ACTIVE'))
    void toggle(studio, row('a', 'ACTIVE'))
    await e.answers(0, lostCall)
    await e.reads(row('a', 'ACTIVE'))
    expect(result()?.text).toBe(NO_ANSWER)
  })

  it('shows a refusal that the topic tells after the answer was yes', async () => {
    const { e, studio, result } = await shown(row('a', 'ACTIVE'))
    void toggle(studio, row('a', 'ACTIVE'))
    await e.answers(0, accepted)
    await e.delta('a', 'REJECTED', { reason_code: 'UNKNOWN_ID', evidence: {} })
    await e.reads(row('a', 'ACTIVE'))
    expect(result()).toEqual({ id: 'a', ok: false, text: 'Intellect refused this. Nothing was changed. (UNKNOWN_ID)' })
  })

  it('does not take the word about another definition, or another state, for its own', async () => {
    const { e, studio, busy } = await shown(row('a', 'ACTIVE'), row('b', 'ACTIVE'))
    void toggle(studio, row('a', 'ACTIVE'))
    await e.answers(0, accepted)
    await e.delta('b', 'PAUSED')
    await e.delta('a', 'ACTIVE')
    await e.reads(row('a', 'ACTIVE'))
    expect(busy()).toEqual(['a'])
  })

  it('takes a command for another definition while one waits', async () => {
    const { e, studio, busy } = await shown(row('a', 'ACTIVE'), row('b', 'ACTIVE'))
    void toggle(studio, row('a', 'ACTIVE'))
    void toggle(studio, row('b', 'ACTIVE'))
    expect(e.sent).toEqual(['pause a 2', 'pause b 2'])
    expect(busy()).toEqual(['a', 'b'])
  })

  it('ends what was accepted when the changes were missed, and leaves what has no answer yet', async () => {
    const { e, studio, result, busy } = await shown(row('a', 'ACTIVE'), row('b', 'ACTIVE'))
    void toggle(studio, row('a', 'ACTIVE'))
    void toggle(studio, row('b', 'ACTIVE'))
    await e.answers(0, accepted)
    await e.say({ kind: 'stale' })
    await e.snapshot(row('a', 'ACTIVE'), row('b', 'ACTIVE'))
    expect(result()).toEqual({ id: 'a', ok: false, text: LINK_LOST })
    expect(busy()).toEqual(['b'])
  })

  it('renames, archives and restores, each at the engine’s own word', async () => {
    const { e, studio, result } = await shown(row('a', 'DRAFT'))
    const done = async (n: number, state: string) => {
      await e.answers(n, accepted)
      await e.delta('a', state)
      await e.reads(row('a', 'DRAFT'))
      return result()?.text
    }
    void rename(studio, 'a', 'New name')
    expect(await done(0, 'RENAMED')).toBe('Renamed. The name is the only thing that changed.')
    void archive(studio, 'a')
    expect(await done(1, 'ARCHIVED')).toBe('Archived. Its history stays.')
    void restore(studio, 'a', 'pw')
    expect(await done(2, 'DRAFT')).toBe('Restored as a new draft. It runs nothing.')
    expect(e.sent).toEqual(['rename a New name', 'archive a', 'restore a pw'])
  })

  it('keeps a refusal of a restore until it is closed, and keeps no password', async () => {
    const { e, studio, result } = await shown(row('a', 'ARCHIVED'))
    const outcome = restore(studio, 'a', 'wrong')
    await e.answers(0, refused)
    await e.reads(row('a', 'ARCHIVED'))
    expect(await outcome).toEqual({ ok: false, text: 'A sample day is loaded.' })
    expect(result()).toEqual({ id: 'a', ok: false, text: 'A sample day is loaded.' })
    expect(JSON.stringify([...studio.get().results])).not.toContain('wrong')
    studio.dismiss('a')
    expect(result()).toBeNull()
  })

  it('gives the new id once the list holds it, one new definition at a time', async () => {
    const { e, studio, result, busy } = await shown()
    const first = create(studio, { kind: 'SCANNER', name: 'x' })
    void create(studio, { kind: 'SCANNER', name: 'x' })
    expect(e.sent).toHaveLength(1)
    expect(busy()).toEqual([NEW])
    let got: string | null = null
    void first.then((made) => { got = made.id })
    await e.answers(0, answer({ id: 'n', command_id: 'c' }))
    expect(got).toBeNull()
    await e.reads(row('n', 'DRAFT'))
    expect(got).toBe('n')
    expect(result()?.text).toBe('Draft created. It runs nothing.')
  })

  it('gives no id for a refused duplicate or create', async () => {
    const { e, studio, result } = await shown(row('a', 'ACTIVE'))
    const copy = duplicate(studio, 'a')
    await e.answers(0, refused)
    await e.reads(row('a', 'ACTIVE'))
    expect(await copy).toMatchObject({ id: null })
    expect(result()).toEqual({ id: 'a', ok: false, text: 'A sample day is loaded.' })
    const made = create(studio, { template: 't' })
    await e.answers(1, refused)
    await e.reads(row('a', 'ACTIVE'))
    expect(await made).toEqual({ id: null, outcome: { ok: false, text: 'A sample day is loaded.' } })
    expect(result()).toEqual({ id: NEW, ok: false, text: 'A sample day is loaded.' })
  })
})

describe('what was said at a definition', () => {
  const toldNo = async (first: DefinitionRow, other: DefinitionRow) => {
    const rows = [first, other]
    const s = await shown(...rows)
    void toggle(s.studio, first)
    await s.e.answers(0, refused)
    await s.e.reads(...rows)
    return s
  }

  it('stays for each until the next press on that one', async () => {
    const { e, studio } = await toldNo(row('a', 'PAUSED'), row('b', 'PAUSED'))
    void toggle(studio, row('b', 'PAUSED'))
    await e.answers(1, refused)
    await e.reads(row('a', 'PAUSED'), row('b', 'PAUSED'))
    expect([...studio.get().results.keys()]).toEqual(['a', 'b'])
    void toggle(studio, row('a', 'PAUSED'))
    expect([...studio.get().results.keys()]).toEqual(['b'])
  })

  it('stays when the page is left and shown again, but for what was done', async () => {
    const { e, studio } = await toldNo(row('a', 'PAUSED'), row('b', 'ACTIVE'))
    void toggle(studio, row('b', 'ACTIVE'))
    await e.answers(1, accepted)
    await e.delta('b', 'PAUSED')
    await e.reads(row('a', 'PAUSED'), row('b', 'PAUSED'))
    studio.attach()
    expect([...studio.get().results.keys()]).toEqual(['a'])
  })
})

describe('what is known', () => {
  it('a refusal is not overwritten by a read that hangs', async () => {
    const { e, studio, result, busy } = await shown(row('a', 'PAUSED'))
    void toggle(studio, row('a', 'PAUSED'))
    await e.answers(0, refused)
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    expect(result()?.text).toBe('A sample day is loaded.')
    expect(busy()).toEqual([])
  })

  it('a success the engine told is not overwritten by a read that hangs', async () => {
    const { e, studio, result } = await shown(row('a', 'PAUSED'))
    void toggle(studio, row('a', 'PAUSED'))
    await e.answers(0, accepted)
    await e.delta('a', 'ACTIVE')
    await vi.advanceTimersByTimeAsync(WAIT_MS)
    expect(result()).toEqual({ id: 'a', ok: true, text: 'Resumed.' })
  })

  it('a success is not overwritten by a snapshot, nor is a refusal', async () => {
    const { e, studio, result } = await shown(row('a', 'PAUSED'))
    void toggle(studio, row('a', 'PAUSED'))
    await e.delta('a', 'ACTIVE')
    await e.answers(0, accepted)
    await e.snapshot(row('a', 'PAUSED'))
    expect(result()).toEqual({ id: 'a', ok: true, text: 'Resumed.' })
    void toggle(studio, row('a', 'PAUSED'))
    await e.answers(1, refused)
    await e.snapshot(row('a', 'ACTIVE'))
    expect(result()?.text).toBe('A sample day is loaded.')
  })

  it('a snapshot that shows what was asked for ends the wait, before the answer and after it', async () => {
    const { e, studio, result, busy } = await shown(row('a', 'PAUSED'))
    void toggle(studio, row('a', 'PAUSED'))
    await e.snapshot(row('a', 'ACTIVE'))
    expect(busy()).toEqual([])
    expect(result()).toEqual({ id: 'a', ok: true, text: 'Resumed.' })
    void toggle(studio, row('a', 'ACTIVE'))
    await e.answers(1, accepted)
    await e.say({ kind: 'stale' })
    await e.snapshot(row('a', 'PAUSED'))
    expect(result()).toEqual({ id: 'a', ok: true, text: 'Paused.' })
  })

  it.each([
    ['rename', (s: Studio) => rename(s, 'a', ' New name '), row('a', 'DRAFT', 'New name'), row('a', 'DRAFT')],
    ['archive', (s: Studio) => archive(s, 'a'), row('a', 'ARCHIVED'), row('a', 'DRAFT')],
    ['restore', (s: Studio) => restore(s, 'a', 'pw'), row('a', 'DRAFT'), row('a', 'ARCHIVED')],
  ])('a snapshot shows a done %s, and one without it does not', async (_, press, done, not) => {
    const { e, studio, busy } = await shown(row('a', 'DRAFT'))
    void press(studio)
    await e.snapshot(not)
    expect(busy()).toEqual(['a'])
    await e.snapshot(done)
    expect(busy()).toEqual([])
  })
})

describe('the list is read again', () => {
  const finishing = (state: DefinitionRow['state'], open: number | null): DefinitionRow => ({ ...row('s', state), kind: 'STRATEGY', open_trades: open })

  it('each time the page is shown again', () => shown(row('a', 'PAUSED')).then(({ e, studio }) => {
    studio.detach()
    studio.attach()
    expect(e.waitingReads()).toHaveLength(1)
  }))

  it('every half minute while a strategy finishes trades and the page is shown, else not', async () => {
    const { e, studio } = await shown(finishing('PAUSED', 1))
    await vi.advanceTimersByTimeAsync(READ_AGAIN_MS - 1)
    expect(e.waitingReads()).toHaveLength(0)
    await vi.advanceTimersByTimeAsync(1)
    expect(e.waitingReads()).toHaveLength(1)
    await e.reads(finishing('PAUSED', 1))
    await vi.advanceTimersByTimeAsync(READ_AGAIN_MS)
    expect(e.waitingReads()).toHaveLength(1)
    await e.reads(finishing('PAUSED', 0))
    await vi.advanceTimersByTimeAsync(3 * READ_AGAIN_MS)
    expect(e.waitingReads()).toHaveLength(0)
    await e.snapshot(finishing('ARCHIVED', 2))
    studio.detach()
    await vi.advanceTimersByTimeAsync(3 * READ_AGAIN_MS)
    expect(e.waitingReads()).toHaveLength(0)
  })

  it.each([['ACTIVE', 1], ['PAUSED', 0], ['PAUSED', null]] as const)('not for a strategy that is %s with %s open', async (state, open) => {
    const { e } = await shown(finishing(state, open))
    await vi.advanceTimersByTimeAsync(3 * READ_AGAIN_MS)
    expect(e.waitingReads()).toHaveLength(0)
  })
})

describe('Try again', () => {
  it('lets the old subscription go once and never has two', async () => {
    const { e, studio } = await shown()
    await e.say(refused)
    studio.retry()
    studio.retry()
    await e.turn()
    expect(e.watching()).toBe(1)
  })

  it('works though the old subscription never answers that it is gone', () => {
    const e = engine()
    let watches = 0
    const studio = createStudio({ ...e.fake, watch: () => { watches += 1; return () => new Promise(() => undefined) } })
    studio.attach()
    studio.retry()
    expect(watches).toBe(2)
  })
})
