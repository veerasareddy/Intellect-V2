// @vitest-environment jsdom
// What the review of the player asked for: a command that never ends, keys that stay in the
// banner, a way back from a broken topic, plain words, and figures that are read from the engine.
import { act } from 'react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Accepted } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import { usePlayer } from './context'
import { LockedBanner } from './LockedBanner'
import { PlayerPage } from './PlayerPage'
import { RESTART_WAIT_MS } from './useCommands'
import { accepted, button, buttons, drawer, fake, LOADED, mount, press, record, say, SESSIONS, told, type } from './testKit'
import { amountClear, capitalText, kindText, sessionName } from './words'

afterEach(() => { vi.useRealTimers() })

const STUCK = 'Nothing has happened for half a minute. Quit Intellect and open it again.'
const RESTARTING = 'Intellect is closing and starting again.'
const UNCLEAR = 'Check the amount: digits only, above zero.'
const never = () => new Promise<never>(() => undefined)
const refused = (message: string) => Promise.resolve<Answer<Accepted>>({ kind: 'refused', refusal: { reason_code: 'X', message, evidence: {} } })
const pass = async (ms: number) => { await act(async () => { await vi.advanceTimersByTimeAsync(ms) }) }
const banner = (view: ParentNode) => view.querySelector('[aria-label="Loaded day"]')
const count = (view: ParentNode, text: string) => (view.textContent ?? '').split(text).length - 1

async function typeAndLoad(view: ParentNode, amount: string) {
  await type(view, 'start-capital', amount)
  await press(view, 'Load the day')
}

async function lockedBanner(engine = fake()) {
  const owner = { status: () => Promise.resolve({ kind: 'answer' as const, data: { data_state: 'READY' as const, session: { session: 'sample-day', kind: 'SYNTHETIC' as const } } }) }
  const view = await mount(engine, <LockedBanner owner={owner} player={engine} />)
  return { view, engine }
}

describe('a LOAD or a LEAVE that does not end', () => {
  it('a LOAD that is never answered: after half a minute, not before, what to do; never a second send', async () => {
    const engine = fake()
    engine.load.mockImplementation(never)
    const view = await mount(engine)
    await say(engine, { loaded: null })
    vi.useFakeTimers()
    await typeAndLoad(view, '25000')
    expect(RESTART_WAIT_MS).toBe(30_000)
    await pass(RESTART_WAIT_MS - 1)
    expect(view.textContent).not.toContain(STUCK)
    await pass(1)
    expect(count(view, STUCK)).toBe(1)
    expect(button(view, 'Load the day').disabled).toBe(true)
    await pass(RESTART_WAIT_MS * 3)
    expect(engine.load).toHaveBeenCalledTimes(1)
  })

  it('an accepted LOAD is said on every page, once, and then what to do', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: null })
    vi.useFakeTimers()
    await typeAndLoad(view, '25000')
    expect(count(view, RESTARTING)).toBe(1)
    await pass(RESTART_WAIT_MS)
    expect(count(view, STUCK)).toBe(1)
    expect(view.textContent).not.toContain(RESTARTING)
  })

  it('an accepted LOAD is said outside the player page too', async () => {
    const engine = fake()
    const Elsewhere = () => {
      const player = usePlayer()
      return <button type="button" onClick={() => { player?.load('sample-day', '1', 'SHIPPED') }}>elsewhere</button>
    }
    const view = await mount(engine, <Elsewhere />)
    await say(engine, { loaded: null })
    expect(view.textContent).toBe('elsewhere')
    await press(view, 'elsewhere')
    expect(view.textContent).toContain(RESTARTING)
  })

  it('a LEAVE with no restart, and a LEAVE with no answer, on the banner', async () => {
    for (const answer of [() => Promise.resolve(accepted), never]) {
      const engine = fake()
      engine.leave.mockImplementation(answer)
      const view = await mount(engine, null)
      await say(engine, { loaded: LOADED })
      vi.useFakeTimers()
      await press(view, 'Leave')
      await pass(RESTART_WAIT_MS)
      expect(count(view, STUCK)).toBe(1)
      expect(engine.leave).toHaveBeenCalledTimes(1)
      expect(button(view, 'Leave').disabled).toBe(true)
      vi.useRealTimers()
    }
  })

  it('the same on the locked page', async () => {
    const engine = fake()
    engine.leave.mockImplementation(never)
    const { view } = await lockedBanner(engine)
    vi.useFakeTimers()
    await press(view, 'Leave')
    await pass(RESTART_WAIT_MS)
    expect(view.textContent).toContain(STUCK)
    expect(engine.leave).toHaveBeenCalledTimes(1)
  })

  it('a refused LEAVE says why and never says that nothing happened', async () => {
    const engine = fake()
    engine.leave.mockImplementation(() => refused('Not now.'))
    const view = await mount(engine, null)
    await say(engine, { loaded: LOADED })
    vi.useFakeTimers()
    await press(view, 'Leave')
    await pass(RESTART_WAIT_MS)
    expect(view.textContent).toContain('Not now.')
    expect(view.textContent).not.toContain(STUCK)
  })

  it('a LEAVE that is refused only after half a minute: the refusal takes the place of the words', async () => {
    const engine = fake()
    engine.leave.mockImplementation(async () => {
      await new Promise((go) => { setTimeout(go, RESTART_WAIT_MS + 5000) })
      return refused('Not now.')
    })
    const view = await mount(engine, null)
    await say(engine, { loaded: LOADED })
    vi.useFakeTimers()
    await press(view, 'Leave')
    await pass(RESTART_WAIT_MS)
    expect(view.textContent).toContain(STUCK)
    await pass(5000)
    expect(view.textContent).toContain('Not now.')
    expect(view.textContent).not.toContain(STUCK)
  })

  it('a PLAY that takes long says nothing of quitting', async () => {
    const engine = fake()
    engine.drive.mockImplementation(never)
    const view = await mount(engine, null)
    await say(engine, { loaded: LOADED })
    await press(view, 'Play and events')
    vi.useFakeTimers()
    await press(view, 'Play')
    await pass(RESTART_WAIT_MS)
    expect(view.textContent).not.toContain(STUCK)
  })
})

describe('keys on the banner', () => {
  const pressKey = async (target: Element, key: string) => {
    await act(async () => { target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true })); await Promise.resolve() })
  }
  const heard = async (target: Element, keys: readonly string[]) => {
    const spy = vi.fn<(e: KeyboardEvent) => void>()
    window.addEventListener('keydown', spy)
    for (const key of keys) await pressKey(target, key)
    window.removeEventListener('keydown', spy)
    return spy.mock.calls.map(([e]) => e.key)
  }
  const KEYS = ['Enter', ' ', 'b', 'x', 'Escape']

  it('stay with the banner, all but Escape, which only ever takes something back', async () => {
    const engine = fake()
    const view = await mount(engine, null)
    await say(engine, { loaded: LOADED })
    expect(await heard(button(view, 'Leave'), KEYS)).toEqual(['Escape'])
  })

  it('also on the locked page, on a day that was not loaded, when nothing is known and while the app restarts', async () => {
    const { view } = await lockedBanner()
    expect(await heard(button(view, 'Leave'), KEYS)).toEqual(['Escape'])

    const refused = fake()
    const second = await mount(refused, null)
    await say(refused, { loaded: null, not_loaded: { reason_code: 'X', message: 'why', evidence: {} } })
    expect(await heard(second.querySelector('a') ?? second, KEYS)).toEqual(['Escape'])

    const lost = fake()
    const third = await mount(lost, null)
    await act(async () => { lost.player.set({ problem: 'why' }); await Promise.resolve() })
    expect(await heard(button(third, 'Try again'), KEYS)).toEqual(['Escape'])

    const going = fake()
    const fourth = await mount(going)
    await say(going, { loaded: null })
    await typeAndLoad(fourth, '25000')
    const line = fourth.querySelector('[role="status"]')
    expect(line?.textContent).toContain(RESTARTING)
    expect(await heard(line ?? fourth, KEYS)).toEqual(['Escape'])
  })
})

describe('what the banner says of the other pages and of a broken topic', () => {
  it('says which pages show the day and that other figures are examples, only while one is loaded', async () => {
    const engine = fake()
    const view = await mount(engine, null)
    await say(engine, { loaded: LOADED })
    expect(banner(view)?.textContent).toContain('Only Options, Trade Story, Portfolio, Analytics, and the chart and the chain on Manual show this day. Other trading figures are examples.')
    expect(banner(view)?.textContent).toContain('The day is invented, so its results are no evidence.')
    await say(engine, { loaded: { ...LOADED, kind: 'RECORDED' } })
    expect(banner(view)?.textContent).not.toContain('no evidence')
    await say(engine, { loaded: null })
    expect(view.textContent).not.toContain('examples')
  })

  it('offers Try again when the topic failed, and not while it is only late', async () => {
    const engine = fake()
    const view = await mount(engine, null)
    await say(engine, { loaded: LOADED }, { current: false })
    expect(buttons(view, 'Try again')).toHaveLength(0)
    await say(engine, { loaded: LOADED }, { current: false, problem: 'why' })
    await press(view, 'Try again')
    expect(engine.player.retry).toHaveBeenCalledTimes(1)
    await say(engine, { loaded: LOADED })
    expect(buttons(view, 'Try again')).toHaveLength(0)
  })

  it('does not say that it cannot tell while it knows', async () => {
    const engine = fake()
    const view = await mount(engine, null)
    await say(engine, { loaded: null }, { current: false, problem: 'why' })
    expect(view.textContent).not.toContain('cannot tell')
  })

  it('the page does not go on asking when the topic has failed', async () => {
    const engine = fake()
    const view = await mount(engine)
    await act(async () => { engine.player.set({ problem: 'why' }); await Promise.resolve() })
    expect(view.textContent).not.toContain('Asking whether a day is loaded.')
    expect(view.textContent).toContain('Intellect cannot tell whether a day is loaded.')
  })
})

describe('the words', () => {
  it('names the sample day and any other, with the date written out', () => {
    expect(sessionName('sample-day', '20270310')).toBe('Sample day, March 10, 2027')
    expect(sessionName('2026-12-01', '20261201')).toBe('2026-12-01, December 1, 2026')
    expect(sessionName('sample-day')).toBe('Sample day')
    expect(sessionName('x', 'soon')).toBe('x, soon')
  })

  it('explains the label of invented data', () => {
    expect(kindText('SYNTHETIC')).toBe('SYNTHETIC (invented)')
    expect(kindText('RECORDED')).toBe('RECORDED')
  })

  it.each([
    ['25000.00', '$25,000.00'], ['1000000', '$1,000,000.00'], ['999.5', '$999.50'], ['0.05', '$0.05'],
    ['9007199254740993.01', '$9,007,199,254,740,993.01'], ['', 'USD '], ['—', 'USD —'],
  ])('writes the capital %s as %s without working it out', (sent, shown) => {
    expect(capitalText(sent)).toBe(shown)
  })

  it.each(['25000', '25000.5', '25000.00', '0.01', '1'])('takes %s as an amount', (text) => {
    expect(amountClear(text)).toBe(true)
  })

  it.each(['', '0', '0.00', '25.000', '25,000', '25 000', '-5', '+5', '1e3', '.5', '5.', '$5', 'abc'])('does not take %s as an amount', (text) => {
    expect(amountClear(text)).toBe(false)
  })

  it('writes the same names on the banner, the drawer and the page', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: LOADED })
    expect(banner(view)?.textContent).toContain('SYNTHETIC (invented) Sample day, March 10, 2027 · 09:29:00 ET · Standing still')
    expect(view.textContent).toContain('$25,000.00')
    expect(view.textContent).toContain('The ones that come with Intellect')
    expect(drawer(view).getAttribute('aria-label')).toBe('Play and events · SYNTHETIC (invented)')
  })
})

describe('the amount that is typed', () => {
  it('is not sent when it is not clear, and the old refusal of the engine goes', async () => {
    const engine = fake()
    engine.load.mockImplementationOnce(() => refused('Too much.'))
    const view = await mount(engine)
    await say(engine, { loaded: null })
    await typeAndLoad(view, '99999999999')
    expect(view.textContent).toContain('Too much.')
    for (const amount of ['25.000', '25,000']) {
      await typeAndLoad(view, amount)
      expect(view.querySelector('[role="alert"]')?.textContent).toBe(UNCLEAR)
    }
    expect(engine.load).toHaveBeenCalledTimes(1)
    expect(view.textContent).not.toContain('Too much.')
    await type(view, 'start-capital', '2500')
    expect(view.textContent).not.toContain(UNCLEAR)
    await press(view, 'Load the day')
    expect(engine.load).toHaveBeenLastCalledWith('sample-day', '2500', 'SHIPPED', null)
  })

  it('cannot be changed while a command is on its way, and its hint is tied to it', async () => {
    const engine = fake()
    engine.load.mockImplementation(never)
    const view = await mount(engine)
    await say(engine, { loaded: null })
    const field = view.querySelector('input#start-capital')
    const hint = view.querySelector(`#${field?.getAttribute('aria-describedby') ?? 'none'}`)
    expect(hint?.textContent).toContain('Type the amount in digits')
    expect((field as HTMLInputElement).disabled).toBe(false)
    await typeAndLoad(view, '25000')
    expect((field as HTMLInputElement).disabled).toBe(true)
  })

  it('a refusal is forgotten when the page is left', async () => {
    const engine = fake()
    engine.load.mockImplementation(() => refused('Too much.'))
    let show: (on: boolean) => void = () => undefined
    const { useState } = await import('react')
    function Pages() {
      const [on, setOn] = useState(true)
      show = setOn
      return on ? <PlayerPage /> : <p>away</p>
    }
    const view = await mount(engine, <Pages />)
    await say(engine, { loaded: null })
    await typeAndLoad(view, '25000')
    expect(view.textContent).toContain('Too much.')
    await act(async () => { show(false); await Promise.resolve() })
    await act(async () => { show(true); await Promise.resolve() })
    expect(view.textContent).not.toContain('Too much.')
  })
})

describe('what the review found unproven', () => {
  it('a new command takes the old refusal away', async () => {
    const engine = fake()
    engine.drive.mockImplementationOnce(() => refused('Not now.'))
    const view = await mount(engine, null)
    await say(engine, { loaded: LOADED })
    await press(view, 'Play and events')
    await press(view, 'Play')
    expect(view.textContent).toContain('Not now.')
    await press(view, 'Step')
    expect(view.textContent).not.toContain('Not now.')
  })

  it.each([
    [{}, 'SYNTHETIC (invented)', '09:29:00 ET', 'Standing still'],
    [{ kind: 'RECORDED', playing: true, position: '2027-03-10T10:15:30.000-05:00' } as const, 'RECORDED', '10:15:30 ET', 'Playing'],
  ])('the page reads its data, time and state from the topic: %o', async (more, data, time, state) => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: { ...LOADED, ...more } })
    const row = (label: string) => [...view.querySelectorAll('span, div')].find((el) => el.textContent === label)?.parentElement?.textContent
    expect(row('Data')).toBe(`Data${data}`)
    expect(row('Time of the day')).toBe(`Time of the day${time}`)
    expect(row('State')).toBe(`State${state}`)
    expect(drawer(view).getAttribute('aria-label')).toBe(`Play and events · ${data}`)
  })

  it('the drawer says that its figures may be old', async () => {
    const engine = fake()
    const view = await mount(engine, null)
    await say(engine, { loaded: LOADED })
    await press(view, 'Play and events')
    await say(engine, { loaded: LOADED }, { current: false })
    expect(drawer(view).textContent).toContain('These figures may be old')
  })

  it('says why when the list of days gets no answer', async () => {
    const engine = fake({ kind: 'bridge_error', message: 'x' })
    const view = await mount(engine)
    await say(engine, { loaded: null })
    expect(view.querySelector('[role="alert"]')?.textContent).toBe('Intellect’s engine did not answer.')
    expect(SESSIONS.sessions).toHaveLength(1)
  })
})

describe('the drawer', () => {
  it('says that it holds the last 150 events', async () => {
    const engine = fake()
    const view = await mount(engine, null)
    await say(engine, { loaded: LOADED })
    await told(engine, [record('a', '2027-03-10T09:28:00.000-05:00')])
    await press(view, 'Play and events')
    expect(drawer(view).querySelector('h3')?.textContent).toBe('The last 150 events')
    expect(drawer(view).querySelector('ul')?.getAttribute('aria-label')).toBe('The last 150 events')
  })

  it('says that no record of a step has come only once the step is answered and the records are current', async () => {
    const engine = fake()
    let answer: () => void = () => undefined
    engine.drive.mockImplementation(() => new Promise((resolve) => { answer = () => { resolve(accepted) } }))
    const view = await mount(engine, null)
    await say(engine, { loaded: LOADED })
    await told(engine, [])
    await press(view, 'Play and events')
    await press(view, 'Step')
    await say(engine, { loaded: { ...LOADED, position: '2027-03-10T09:29:01.000-05:00' } })
    expect(drawer(view).textContent).toContain('Reading the events…')
    expect(drawer(view).textContent).not.toContain('No record of this step')
    await act(async () => { engine.events.set({ current: false }); answer(); await Promise.resolve() })
    expect(drawer(view).textContent).toContain('Reading the events…')
    await told(engine, [])
    expect(drawer(view).textContent).toContain('No record of this step has come.')
    expect(drawer(view).textContent).not.toContain('Reading the events…')
  })

  it('says, once the day is over, to close the panel and leave', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: { ...LOADED, over: true } })
    await press(view, 'Play and events')
    expect(drawer(view).textContent).toContain('The day is over. Close this panel, then press Leave')
    expect(view.textContent).toContain('The day is over. Press Leave on the banner')
  })
})
