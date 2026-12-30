// @vitest-environment jsdom
// The top bar on an engine whose messages and answers the test sends itself (T-UI-003, T-UI-058).
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { PlayerContext, type Player } from '@/app/player/context'
import type { ShellQuit } from '@/app/stop/shellQuit'
import type { Accepted, Mode, Safety, StopList } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import type { ControlEngine, Open, Planned } from '@/data/controls'
import { SILENT_MS } from '@/data/link'
import { useCommandLock, useLocks } from '@/shared/locks'
import { TopBarFrame } from './TopBarFrame'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const PAPER: Mode = { environment: 'paper', dry_run: { paper: true, live: true }, manual_route: { paper: 'SIM', live: 'SIM' }, kill_switch: false, automated_book: 'DRY' }
const NORMAL: Safety = { state: 'NORMAL', blocks: [], halt: null }
const HALTED: Safety = {
  state: 'HALTED', blocks: [],
  halt: { cause: 'journal_append_failures', since_ts_ns: 1, since: '2027-03-10T10:05:00-05:00', conditions: [{ invariant: 'journal_append_failures', healthy: false }] },
}

interface Held<T> { data: T | null; current: boolean; problem: string | null }
function copy<T>() {
  let held: Held<T> = { data: null, current: false, problem: null }
  const readers = new Set<() => void>()
  return {
    get: () => held,
    subscribe: (told: () => void) => { readers.add(told); return () => { readers.delete(told) } },
    retry: vi.fn(),
    set: (next: Partial<Held<T>>) => { held = { ...held, ...next }; readers.forEach((told) => { told() }) },
  }
}

const accepted: Answer<Accepted> = { kind: 'answer', data: { command_id: 'c' } }
const refused = (reason_code: string, message: string, evidence: Record<string, unknown> = {}): Answer<Accepted> =>
  ({ kind: 'refused', refusal: { reason_code, message, evidence } })
const list: StopList = {
  token: 'st_1', in_session_window: true, state_known: true, positions: [], orders: [], venues_not_ready: [], halt: null, fees_not_final: 0,
}

function fake() {
  let stale = false
  return {
    mode: copy<Mode>(),
    safety: copy<Safety>(),
    open: copy<Open>(),
    system: copy<Planned>(),
    linkStale: () => stale,
    lose: () => { stale = true },
    find: () => { stale = false },
    killSwitch: vi.fn<ControlEngine['killSwitch']>(() => Promise.resolve(accepted)),
    dryRun: vi.fn<ControlEngine['dryRun']>(() => Promise.resolve(accepted)),
    resume: vi.fn<ControlEngine['resume']>(() => Promise.resolve(accepted)),
    shutdown: vi.fn<ControlEngine['shutdown']>(() => Promise.resolve(accepted)),
    restart: vi.fn<ControlEngine['restart']>(() => Promise.resolve(accepted)),
    quitAnyway: vi.fn<ControlEngine['quitAnyway']>(() => Promise.resolve(accepted)),
    keepRunning: vi.fn<ControlEngine['keepRunning']>(() => Promise.resolve(accepted)),
  }
}
type Fake = ReturnType<typeof fake>

const ends: (() => void)[] = []
afterEach(() => {
  ends.splice(0).forEach((end) => { end() })
  vi.useRealTimers()
})

/** A page as the app's pages are: a command that asks `shared/locks`, and a tab that does not. */
function Probe({ name }: { name: string }) {
  const lock = useCommandLock()
  const { opening } = useLocks()
  return (
    <>
      <button type="button" {...lock()}>{name} command</button>
      <button type="button">{name} tab</button>
      <output data-entry={opening('SPX') ?? ''} />
    </>
  )
}
const played = { loaded: { session: 'sample-day' } } as unknown as Player

async function mount(engine: Fake | null, signOut = vi.fn(), day: Player | null = null, quit?: ShellQuit) {
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.setAttribute('open', '') }
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.removeAttribute('open') }
  const view = document.body.appendChild(document.createElement('div'))
  const root = createRoot(view)
  ends.push(() => { act(() => { root.unmount() }); view.remove() })
  await act(async () => {
    root.render(<PlayerContext.Provider value={day}><TopBarFrame engine={engine} username="Owner" signOut={signOut} quit={quit} bell={<span>bell</span>} banner={<Probe name="Banner" />}><Probe name="Page" /></TopBarFrame></PlayerContext.Provider>)
    await Promise.resolve()
  })
  return view
}
const say = async (engine: Fake, mode: Mode | null, safety: Safety | null = NORMAL) => {
  await act(async () => {
    if (mode !== null) engine.mode.set({ data: mode, current: true, problem: null })
    if (safety !== null) engine.safety.set({ data: safety, current: true, problem: null })
    if (mode !== null) engine.open.set({ data: NOTHING_OPEN, current: true, problem: null })
    if (mode !== null) engine.system.set({ data: RUNNING, current: true, problem: null })
    await Promise.resolve()
  })
}
const NOTHING_OPEN: Open = { positions: 0, orders: 0, unmatched: 0 }
const RUNNING: Planned = { platform_mode: 'READY', stop: null }
const STOPPING: Planned = { platform_mode: 'SHUTTING_DOWN', stop: { restarts: true, asked: null } }
const planned = async (engine: Fake, data: Planned) => {
  await act(async () => { engine.system.set({ data, current: true }); await Promise.resolve() })
}
const entry = (view: ParentNode) => view.querySelector('output')?.getAttribute('data-entry') ?? ''
const all = (view: ParentNode, name: string) => [...view.querySelectorAll('button')].filter((b) => (b.getAttribute('aria-label') ?? b.textContent) === name)
function button(view: ParentNode, name: string): HTMLButtonElement {
  const [found] = all(view, name)
  if (found === undefined) throw new Error(`no button ${name} in: ${view.textContent ?? ''}`)
  return found
}
const press = async (view: ParentNode, name: string) => { await act(async () => { button(view, name).click(); await Promise.resolve() }) }
const bar = (view: ParentNode) => view.querySelector('section[aria-label="Top bar"]')?.textContent ?? ''
const words = (view: ParentNode) => view.textContent ?? ''
const disabled = (view: ParentNode, name: string) => button(view, name).disabled || button(view, name).closest('fieldset:disabled') !== null

async function type(view: ParentNode, value: string) {
  const field = view.querySelector<HTMLInputElement>('input[type="password"]')
  if (field === null) throw new Error('no password field')
  await act(async () => {
    Reflect.set(HTMLInputElement.prototype, 'value', value, field)
    field.dispatchEvent(new Event('input', { bubbles: true }))
    await Promise.resolve()
  })
}

describe('what the bar says (T-UI-003)', () => {
  it('names the environment, the Auto chip, the manual route, the engine link and every control', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, PAPER)
    for (const text of ['INTELLECT', 'PAPER', 'AUTO: DRY RUN', '🧪 SIM', 'ENGINE ONLINE']) expect(bar(view)).toContain(text)
    expect(bar(view)).toMatch(/\d\d:\d\d:\d\d ET/)
    for (const name of ['Engage kill switch', 'Turn Dry Run off', 'Restart system', 'Shutdown system', 'Sign out']) expect(disabled(view, name)).toBe(false)
    expect(words(view)).not.toContain('DEGRADED')
    expect(words(view)).not.toContain('HALTED')
  })

  it('says real orders in live with Dry Run off, and the live account as real money', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { ...PAPER, environment: 'live', dry_run: { paper: true, live: false }, manual_route: { paper: 'SIM', live: 'ACCOUNT' } })
    for (const text of ['LIVE', 'AUTO: REAL ORDERS', 'LIVE ACCOUNT — REAL MONEY']) expect(bar(view)).toContain(text)
    expect(bar(view)).not.toContain('PAPER')
    expect(disabled(view, 'Turn Dry Run on')).toBe(false)
  })

  it('reads the route and the Dry Run of the environment in force, not of the other', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { ...PAPER, dry_run: { paper: false, live: true }, manual_route: { paper: 'ACCOUNT', live: 'SIM' } })
    expect(bar(view)).toContain('AUTO: PAPER ORDERS')
    expect(bar(view)).toContain('PAPER ACCOUNT')
    expect(bar(view)).not.toContain('SIM')
  })

  it('shows an unknown environment as unknown, and holds entries and Dry Run only', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, null)
    expect(bar(view)).toContain('ENVIRONMENT UNKNOWN')
    expect(bar(view)).not.toContain('PAPER')
    expect(words(view)).toContain('Waiting for the engine to say which environment it is in.')
    expect(disabled(view, 'Dry Run unknown')).toBe(true)
    expect(button(view, 'Dry Run unknown').title).toContain('which environment')
    expect(entry(view)).toContain('which environment')
    for (const name of ['Engage kill switch', 'Restart system', 'Shutdown system', 'Sign out', 'Page command']) expect(disabled(view, name)).toBe(false)
    await press(view, 'Engage kill switch')
    expect(engine.killSwitch.mock.calls).toEqual([[true]])
  })

  it('shows a copy that is no longer current as unknown, never as it was', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { ...PAPER, kill_switch: true })
    await act(async () => { engine.mode.set({ current: false }); engine.safety.set({ current: false }); await Promise.resolve() })
    expect(bar(view)).toContain('ENVIRONMENT UNKNOWN')
    expect(bar(view)).toContain('SAFETY UNKNOWN')
    expect(words(view)).not.toContain('Positions stay open')
    // Not known to be engaged, so it can be engaged: that only reduces.
    expect(disabled(view, 'Engage kill switch')).toBe(false)
  })

  it('says why the engine gave no modes, and asks again when pressed', async () => {
    const engine = fake()
    const view = await mount(engine)
    await act(async () => { engine.mode.set({ problem: 'Refused by the engine (X)' }); await Promise.resolve() })
    expect(words(view)).toContain('Refused by the engine (X)')
    await press(view, 'Try again')
    expect(engine.mode.retry).toHaveBeenCalledTimes(1)
    expect(engine.safety.retry).toHaveBeenCalledTimes(1)
  })

  it('has no engine in a browser: unknown, nothing to press but Sign out', async () => {
    const signOut = vi.fn()
    const view = await mount(null, signOut)
    expect(bar(view)).toContain('ENVIRONMENT UNKNOWN')
    expect(bar(view)).toContain('NO ENGINE IN A BROWSER')
    // The chip says it once; no second line takes room from the page.
    expect(words(view)).not.toContain('No engine runs in a browser.')
    for (const name of ['Kill switch', 'Dry Run unknown', 'Restart system', 'Shutdown system']) expect(disabled(view, name)).toBe(true)
    // The prototype's pages are not locked by an engine it never had.
    expect(disabled(view, 'Page command')).toBe(false)
    expect(entry(view)).toBe('')
    expect(words(view)).not.toContain('Stops run on this computer')
    await press(view, 'Sign out')
    expect(signOut).toHaveBeenCalledTimes(1)
  })

  it('shows the line about engine-side stops while exposure is open or not known (25 §10)', async () => {
    const line = 'Stops run on this computer. If it sleeps or loses power, only the resting target sell at the broker protects you.'
    const engine = fake()
    const view = await mount(engine)
    expect(words(view)).toContain(line)
    await say(engine, PAPER)
    expect(words(view)).not.toContain(line)
    for (const [open, said] of [
      [{ positions: 2, orders: 1, unmatched: 0 }, '2 positions open · 1 order working.'],
      [{ positions: 1, orders: 0, unmatched: 0 }, '1 position open.'],
      [{ positions: 0, orders: 2, unmatched: 0 }, '2 orders working.'],
      [{ positions: 0, orders: 0, unmatched: 1 }, '1 sale not matched to a trade.'],
    ] as const) {
      await act(async () => { engine.open.set({ data: open }); await Promise.resolve() })
      expect(words(view)).toContain(said + line)
    }
    await act(async () => { engine.open.set({ data: NOTHING_OPEN, current: false }); await Promise.resolve() })
    expect(words(view)).toContain(line)
    expect(words(view)).not.toContain('open.')
  })
})

describe('the kill switch', () => {
  it('engages at once with one press, without a question, and shows it only when the engine says so', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, PAPER)
    await press(view, 'Engage kill switch')
    expect(engine.killSwitch.mock.calls).toEqual([[true]])
    expect(view.querySelector('dialog[open]')).toBeNull()
    expect(words(view)).not.toContain('Positions stay open')
    expect(all(view, 'Release kill switch')).toHaveLength(0)
    await say(engine, { ...PAPER, kill_switch: true })
    expect(words(view)).toContain('Positions stay open')
    expect(disabled(view, 'Flatten All')).toBe(true)
    expect(words(view)).toContain('Flatten All is not available yet')
    expect(all(view, 'Release kill switch')).toHaveLength(1)
  })

  it('releases after one confirmation that says, in the engine’s figures, what starts again', async () => {
    const engine = fake()
    engine.killSwitch.mockResolvedValueOnce(refused('CONFIRMATION_REQUIRED', 'Confirm it.', {
      action: 'Releasing the kill switch', environment: 'PAPER', auto_orders: 'AUTO: DRY RUN', active_strategies: 2,
    }))
    const view = await mount(engine)
    await say(engine, { ...PAPER, kill_switch: true })
    await press(view, 'Release kill switch')
    expect(engine.killSwitch.mock.calls).toEqual([[false, false]])
    const dialog = view.querySelector('dialog[open]')
    expect(dialog?.textContent).toContain('Releasing the kill switch. Environment: PAPER. AUTO: DRY RUN. 2 active strategies can start again.')
    await press(view, 'Cancel')
    expect(engine.killSwitch).toHaveBeenCalledTimes(1)
    engine.killSwitch.mockResolvedValueOnce(refused('CONFIRMATION_REQUIRED', 'Confirm it.', {
      action: 'Releasing the kill switch', environment: 'PAPER', auto_orders: 'AUTO: DRY RUN', active_strategies: 1,
    }))
    await press(view, 'Release kill switch')
    expect(view.querySelector('dialog[open]')?.textContent).toContain('1 active strategy can')
    await press(view, 'Confirm')
    expect(engine.killSwitch.mock.calls.at(-1)).toEqual([false, true])
    expect(view.querySelector('dialog[open]')).toBeNull()
  })

  it('shows a refusal in the engine’s words with its code, and clears it', async () => {
    const engine = fake()
    engine.killSwitch.mockResolvedValueOnce(refused('HALTED_RESUME_REQUIRED', 'Resume first.'))
    const view = await mount(engine)
    await say(engine, { ...PAPER, kill_switch: true })
    await press(view, 'Release kill switch')
    expect(view.querySelector('[role="alert"]')?.textContent).toContain('Resume first. (HALTED_RESUME_REQUIRED)')
    await press(view, 'Dismiss')
    expect(words(view)).not.toContain('Resume first.')
  })

  it('lets one other command go at a time, which says what it waits for, and says when none answered', async () => {
    const engine = fake()
    let answer: (a: Answer<Accepted>) => void = () => undefined
    engine.dryRun.mockImplementationOnce(() => new Promise((resolve) => { answer = resolve }))
    const view = await mount(engine)
    await say(engine, PAPER)
    // Both presses before the screen is drawn again, so the greyed button cannot be what stops the second.
    await act(async () => {
      button(view, 'Turn Dry Run off').click()
      button(view, 'Turn Dry Run off').click()
      await Promise.resolve()
    })
    expect(engine.dryRun).toHaveBeenCalledTimes(1)
    expect(words(view)).toContain('Waiting for the engine’s answer to Dry Run.')
    for (const name of ['Turn Dry Run off', 'Restart system', 'Shutdown system']) {
      expect(disabled(view, name)).toBe(true)
      expect(button(view, name).title).toContain('answer to Dry Run')
    }
    await act(async () => { answer({ kind: 'bridge_error', message: 'gone' }); await Promise.resolve() })
    expect(words(view)).toContain('did not answer')
    expect(disabled(view, 'Turn Dry Run off')).toBe(false)
  })

  it('waits for no other command and no answer (16 §4), and its second press is harmless', async () => {
    const engine = fake()
    engine.dryRun.mockImplementation(() => new Promise(() => undefined))
    engine.killSwitch.mockImplementation(() => new Promise(() => undefined))
    const view = await mount(engine)
    await say(engine, PAPER)
    await press(view, 'Turn Dry Run off')
    expect(disabled(view, 'Engage kill switch')).toBe(false)
    await press(view, 'Engage kill switch')
    await press(view, 'Engage kill switch')
    expect(engine.killSwitch.mock.calls).toEqual([[true], [true]])
  })

  it('can be engaged while a Resume waits for its answer', async () => {
    const engine = fake()
    engine.resume.mockImplementation(() => new Promise(() => undefined))
    const view = await mount(engine)
    await say(engine, PAPER, HALTED)
    await press(view, 'Resume')
    await type(view, 'pw')
    await press(view, 'Resume trading')
    expect(button(view, 'Resume').title).toContain('answer to Resume')
    await press(view, 'Engage kill switch')
    expect(engine.killSwitch).toHaveBeenCalledWith(true)
  })
})

describe('Dry Run', () => {
  it('asks the engine for the environment in force, and shows the refusal', async () => {
    const engine = fake()
    engine.dryRun.mockResolvedValueOnce(refused('VENUE_NOT_READY', 'The paper account is not linked.'))
    const view = await mount(engine)
    await say(engine, PAPER)
    await press(view, 'Turn Dry Run off')
    expect(engine.dryRun.mock.calls).toEqual([['paper', false, false]])
    expect(words(view)).toContain('The paper account is not linked. (VENUE_NOT_READY)')
    expect(bar(view)).toContain('AUTO: DRY RUN')
  })

  it('turns it on without a question, and off in live only after the engine’s confirmation', async () => {
    const engine = fake()
    const live: Mode = { ...PAPER, environment: 'live', dry_run: { paper: true, live: false } }
    const view = await mount(engine)
    await say(engine, live)
    await press(view, 'Turn Dry Run on')
    expect(engine.dryRun.mock.calls).toEqual([['live', true, false]])
    expect(view.querySelector('dialog[open]')).toBeNull()
    engine.dryRun.mockResolvedValueOnce(refused('CONFIRMATION_REQUIRED', 'Confirm it.', {
      action: 'Turning live Dry Run off', environment: 'LIVE', auto_orders: 'AUTO: REAL ORDERS', active_strategies: 1,
    }))
    await say(engine, { ...live, dry_run: { paper: true, live: true } })
    await press(view, 'Turn Dry Run off')
    await press(view, 'Confirm')
    expect(engine.dryRun.mock.calls.at(-1)).toEqual(['live', false, true])
  })
})

describe('the safety state (T-UI-058)', () => {
  it('shows DEGRADED with each scope and reason in the engine’s words', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, PAPER, {
      state: 'DEGRADED', halt: null,
      blocks: [
        { scope: 'INSTRUMENT', key: 'SPX', reason_code: 'FEED_STALE', message: 'The SPX feed is stale.' },
        { scope: 'PLATFORM', reason_code: 'KILL_SWITCH', message: 'The kill switch is on.' },
      ],
    })
    expect(words(view)).toContain('DEGRADED')
    expect(words(view)).toContain('SPX: The SPX feed is stale. (FEED_STALE)')
    expect(words(view)).toContain('All trading: The kill switch is on. (KILL_SWITCH)')
  })

  it('shows HALTED with its cause and what is not healthy, and resumes only with the password', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, PAPER, HALTED)
    expect(words(view)).toContain('HALTED')
    expect(words(view)).toContain('Trading is halted since Mar 10, 10:05 ET: the journal cannot be written.')
    expect(words(view)).toContain('Not healthy: the journal cannot be written')
    await press(view, 'Resume')
    expect(engine.resume).not.toHaveBeenCalled()
    expect(button(view, 'Resume trading').disabled).toBe(true)
    await type(view, 'pw')
    await press(view, 'Resume trading')
    expect(engine.resume.mock.calls).toEqual([['pw']])
    expect(view.querySelector('dialog[open]')).toBeNull()
    expect(words(view)).toContain('HALTED')
    await press(view, 'Resume')
    expect(view.querySelector<HTMLInputElement>('input[type="password"]')?.value).toBe('')
  })

  it('shows the engine’s refusal of a Resume', async () => {
    const engine = fake()
    engine.resume.mockResolvedValueOnce(refused('HALT_CONDITION_UNHEALTHY', 'Still unhealthy.'))
    const view = await mount(engine)
    await say(engine, PAPER, HALTED)
    await press(view, 'Resume')
    await type(view, 'pw')
    await press(view, 'Resume trading')
    expect(words(view)).toContain('Still unhealthy. (HALT_CONDITION_UNHEALTHY)')
  })

  it('does not open a Resume question again after the halt ended or the link was lost', async () => {
    vi.useFakeTimers()
    const engine = fake()
    const view = await mount(engine)
    await say(engine, PAPER, HALTED)
    await press(view, 'Resume')
    await say(engine, PAPER, NORMAL)
    expect(view.querySelector('dialog')).toBeNull()
    await say(engine, PAPER, HALTED)
    expect(view.querySelector('dialog')).toBeNull()
    await press(view, 'Resume')
    engine.lose()
    await act(async () => { await vi.advanceTimersByTimeAsync(1_000) })
    engine.find()
    await act(async () => { await vi.advanceTimersByTimeAsync(1_000) })
    expect(view.querySelector('dialog')).toBeNull()
  })

  it('gives HALTED a tone of its own', async () => {
    const engine = fake()
    const view = await mount(engine)
    const chip = () => [...view.querySelectorAll('[data-tone]')].find((one) => one.textContent === 'HALTED' || one.textContent === 'DEGRADED')
    await say(engine, PAPER, HALTED)
    expect(chip()?.getAttribute('data-tone')).toBe('halted')
    await say(engine, PAPER, { state: 'DEGRADED', blocks: [], halt: null })
    expect(chip()?.getAttribute('data-tone')).toBe('warn')
  })

  it('gives the focus back to the button that asked, after Cancel', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, PAPER)
    button(view, 'Shutdown system').focus()
    await press(view, 'Shutdown system')
    button(view, 'Shutdown system').blur()
    await press(view, 'Cancel')
    expect(document.activeElement).toBe(button(view, 'Shutdown system'))
  })
})

describe('what the pages are told (T-UI-058, 16 §4, §7)', () => {
  const block = (scope: 'INSTRUMENT' | 'PLATFORM', key?: string) =>
    ({ ...(scope === 'PLATFORM' ? { scope } : { scope, key: key ?? '' }), reason_code: 'X', message: `${key ?? 'all'} held` }) as Safety['blocks'][number]

  it('locks nothing in NORMAL', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, PAPER)
    expect(entry(view)).toBe('')
  })

  it('holds entries while anything is unknown', async () => {
    const engine = fake()
    const view = await mount(engine)
    expect(entry(view)).not.toBe('')
    await say(engine, PAPER, null)
    expect(entry(view)).toBe('The safety state is not known.')
    for (const name of ['Page command', 'Engage kill switch', 'Restart system']) expect(disabled(view, name)).toBe(false)
  })

  it('holds entries for the kill switch and for HALTED, and locks no other command', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { ...PAPER, kill_switch: true })
    expect(entry(view)).toContain('kill switch')
    expect(disabled(view, 'Page command')).toBe(false)
    await say(engine, PAPER, HALTED)
    expect(entry(view)).toContain('halted')
    expect(disabled(view, 'Page command')).toBe(false)
  })

  it('holds an entry for a block of the platform or of its own instrument, not of another', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, PAPER, { state: 'DEGRADED', halt: null, blocks: [block('INSTRUMENT', 'QQQ')] })
    expect(entry(view)).toBe('')
    await say(engine, PAPER, { state: 'DEGRADED', halt: null, blocks: [block('INSTRUMENT', 'SPX')] })
    expect(entry(view)).toBe('SPX held (X)')
    await say(engine, PAPER, { state: 'DEGRADED', halt: null, blocks: [block('PLATFORM')] })
    expect(entry(view)).toBe('all held (X)')
  })

  it('stays usable where nothing is commanded when the link is lost, and says why where something is', async () => {
    vi.useFakeTimers()
    const engine = fake()
    const view = await mount(engine)
    await say(engine, PAPER)
    engine.lose()
    await act(async () => { await vi.advanceTimersByTimeAsync(1_000) })
    for (const name of ['Page command', 'Banner command', 'Sign out']) {
      expect(disabled(view, name)).toBe(true)
      expect(button(view, name).title).toBe('The engine link is lost.')
    }
    expect(disabled(view, 'Page tab')).toBe(false)
  })
})

describe('the planned stop', () => {
  it('asks before Shutdown, then shows the engine’s list and confirms with its token', async () => {
    const engine = fake()
    engine.shutdown.mockResolvedValueOnce(refused('STOP_NEEDS_CONFIRMATION', 'Something is open.', { ...list }))
    const view = await mount(engine)
    await say(engine, PAPER)
    await press(view, 'Shutdown system')
    expect(engine.shutdown).not.toHaveBeenCalled()
    await press(view, 'Shut down')
    expect(engine.shutdown.mock.calls).toEqual([[null]])
    expect(words(view)).toContain('Something is open.')
    vi.useFakeTimers()
    await press(view, 'Keep running')
    expect(engine.shutdown).toHaveBeenCalledTimes(1)
  })

  it('asks the engine once, as if Shutdown was pressed, when the shell asks for a Quit, and waits for a link that is back', async () => {
    vi.useFakeTimers()
    const engine = fake()
    engine.shutdown.mockResolvedValueOnce(refused('STOP_NEEDS_CONFIRMATION', 'Something is open.', { ...list }))
    // As the page's own flag: it is down once the question has been taken up.
    let is_asked = true
    const done = vi.fn(() => { is_asked = false })
    const view = await mount(engine, vi.fn(), null, { get asked() { return is_asked }, done })
    await say(engine, PAPER)
    expect(done).toHaveBeenCalledTimes(1)
    expect(engine.shutdown.mock.calls).toEqual([[null]])
    expect(words(view)).toContain('Something is open.')
    expect(words(view)).toContain('bell')
    // Nothing ends until the owner has gone on with the token of that list.
    await act(async () => { await vi.advanceTimersByTimeAsync(1_500) })
    await press(view, 'Shut down anyway')
    expect(engine.shutdown.mock.calls.at(-1)).toEqual(['st_1'])
  })
  it('goes on with the token of the list on screen', async () => {
    vi.useFakeTimers()
    const engine = fake()
    engine.restart.mockResolvedValueOnce(refused('STOP_NEEDS_CONFIRMATION', 'Something is open.', { ...list }))
    const view = await mount(engine)
    await say(engine, PAPER)
    await press(view, 'Restart system')
    expect(engine.restart.mock.calls).toEqual([[null]])
    await act(async () => { await vi.advanceTimersByTimeAsync(1_500) })
    await press(view, 'Restart anyway')
    expect(engine.restart.mock.calls.at(-1)).toEqual(['st_1'])
    // That it restarts is the engine's to say, not the page's.
    expect(words(view)).not.toContain('Intellect is restarting.')
    await planned(engine, STOPPING)
    expect(words(view)).toContain('Intellect is restarting.')
    expect(words(view)).toContain('seconds so far')
  })

  it('locks entries, Restart and Shutdown while the engine stops, and nothing else, until it says so', async () => {
    vi.useFakeTimers()
    const engine = fake()
    const view = await mount(engine)
    await say(engine, PAPER)
    await planned(engine, { platform_mode: 'SHUTTING_DOWN', stop: { restarts: false, asked: null } })
    const stopped = () => {
      expect(words(view)).toContain('Intellect is closing.')
      expect(entry(view)).toBe('Intellect is stopping.')
      for (const name of ['Restart system', 'Shutdown system']) expect(disabled(view, name)).toBe(true)
    }
    stopped()
    for (const name of ['Engage kill switch', 'Turn Dry Run off', 'Page command', 'Banner command']) expect(disabled(view, name)).toBe(false)
    // Silence says nothing: the stop still stands, and every command waits for the link.
    engine.lose()
    await act(async () => { await vi.advanceTimersByTimeAsync(1_000) })
    expect(words(view)).toContain('Intellect is closing.')
    expect(disabled(view, 'Page command')).toBe(true)
    engine.find()
    await act(async () => { engine.system.set({ current: false }); await vi.advanceTimersByTimeAsync(1_000) })
    stopped()
    // "Keep running", a stop that failed or a new start: the engine says another mode.
    await planned(engine, RUNNING)
    expect(words(view)).not.toContain('Intellect is closing.')
    expect(entry(view)).toBe('')
    expect(disabled(view, 'Restart system')).toBe(false)
  })

  it('gives the focus back to Resume once its answer is there', async () => {
    const engine = fake()
    let answer: (a: Answer<Accepted>) => void = () => undefined
    engine.resume.mockImplementationOnce(() => new Promise((resolve) => { answer = resolve }))
    const view = await mount(engine)
    await say(engine, PAPER, HALTED)
    button(view, 'Resume').focus()
    await press(view, 'Resume')
    await type(view, 'pw')
    button(view, 'Resume').blur()
    await press(view, 'Resume trading')
    expect(document.activeElement).toBe(document.body)
    await act(async () => { answer(refused('HALT_CONDITION_UNHEALTHY', 'Still unhealthy.')); await Promise.resolve() })
    expect(document.activeElement).toBe(button(view, 'Resume'))
  })

  it('speaks of a played day only when one is loaded and every row is simulated', async () => {
    const said = 'This is a played day'
    for (const [day, simulated, speaks] of [[played, true, true], [null, true, false], [played, false, false]] as const) {
      const engine = fake()
      const row = { position: '1', side: 'LONG', qty: '1', simulated, protection: 'NONE' } as const
      engine.restart.mockResolvedValueOnce(refused('STOP_NEEDS_CONFIRMATION', 'Something is open.', { ...list, positions: [row] }))
      const view = await mount(engine, vi.fn(), day)
      await say(engine, PAPER)
      await press(view, 'Restart system')
      expect(words(view).includes(said)).toBe(speaks)
      ends.splice(0).forEach((end) => { end() })
    }
  })
})

describe('the lost engine link (REQ-UI-007)', () => {
  it('says how long, that it is the engine and not the broker, and disables every command', async () => {
    vi.useFakeTimers()
    const engine = fake()
    const view = await mount(engine)
    await say(engine, PAPER)
    engine.lose()
    await act(async () => { await vi.advanceTimersByTimeAsync(1_000) })
    const banner = () => view.querySelector('[data-link="lost"]')?.textContent ?? ''
    expect(banner()).toContain(`No word from Intellect’s engine for ${String(SILENT_MS / 1000)} seconds`)
    expect(banner()).toContain('not the broker')
    await act(async () => { await vi.advanceTimersByTimeAsync(3_000) })
    expect(banner()).toContain(`for ${String(SILENT_MS / 1000 + 3)} seconds`)
    expect(bar(view)).toContain('ENGINE LINK LOST')
    expect(bar(view)).toContain('ENVIRONMENT UNKNOWN')
    for (const name of ['Engage kill switch', 'Dry Run unknown', 'Restart system', 'Shutdown system', 'Sign out', 'Page command', 'Banner command']) expect(disabled(view, name)).toBe(true)
    engine.find()
    await act(async () => { await vi.advanceTimersByTimeAsync(1_000) })
    expect(view.querySelector('[data-link="lost"]')).toBeNull()
    expect(disabled(view, 'Page command')).toBe(false)
  })

  it('lets the pages be used while the link holds', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, PAPER)
    expect(disabled(view, 'Page command')).toBe(false)
  })
})

