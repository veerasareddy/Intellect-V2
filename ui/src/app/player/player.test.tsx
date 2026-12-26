// @vitest-environment jsdom
// Each state of the banner, the page and the drawer (M1-72).
import { act, useState } from 'react'
import { describe, expect, it, vi } from 'vitest'
import { eventTitle } from './words'
import { PageBoundary } from './PageBoundary'
import { SampleDayLink } from './SampleDayLink'
import { accepted, button, buttons, drawer, fake, listed, LOADED, mount, press, record, say, SESSIONS, told, type } from './testKit'

const banner = (view: ParentNode) => view.querySelector('[aria-label="Loaded day"]')
const OFF = { loaded: null }
const RESTART = 'Intellect is closing and starting again.'

describe('before the engine has said anything', () => {
  it('shows no banner, offers no form, and says that it is asking', async () => {
    const view = await mount(fake())
    expect(view.textContent).toContain('Asking whether a day is loaded.')
    expect(view.querySelector('form')).toBeNull()
    expect(banner(view)).toBeNull()
  })

  it('says that it cannot tell, with the reason and a way to ask again, when the topic fails', async () => {
    const engine = fake()
    const view = await mount(engine)
    await act(async () => { engine.player.set({ problem: 'the reason' }); await Promise.resolve() })
    expect(view.querySelector('[role="alert"]')?.textContent).toContain('cannot tell whether a sample day is being played. the reason')
    await press(view, 'Try again')
    expect(engine.player.retry).toHaveBeenCalledOnce()
  })
})

describe('with no day loaded', () => {
  it('proposes no capital, keeps Load closed until one is typed, and says why Own is closed', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, OFF)
    const field = view.querySelector<HTMLInputElement>('#start-capital')
    expect(field?.value).toBe('')
    expect(field?.getAttribute('placeholder')).toBeNull()
    expect(button(view, 'Load the day').disabled).toBe(true)
    const radios = [...view.querySelectorAll<HTMLInputElement>('input[name="runs"]')]
    expect(radios.map((radio) => [radio.checked, radio.disabled])).toEqual([[true, false], [false, true]])
    expect(view.textContent).toContain('Not possible in this version yet.')
    expect(view.textContent).toContain('This day is invented. Its results are never evidence for a strategy. It holds SPX and VIX only.')
    expect(view.textContent).toContain('Sample day, March 10, 2027, SYNTHETIC (invented)')
  })

  it('does not send a capital of spaces', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, OFF)
    await type(view, 'start-capital', '   ')
    expect(button(view, 'Load the day').disabled).toBe(true)
    expect(engine.load).not.toHaveBeenCalled()
  })

  it('sends what was typed, once, and says that the app restarts, never that a day is loaded', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, OFF)
    await type(view, 'start-capital', ' 25000 ')
    await press(view, 'Load the day')
    await press(view, 'Load the day')
    expect(engine.load.mock.calls).toEqual([['sample-day', '25000', 'SHIPPED']])
    expect(view.textContent).toContain(RESTART)
    expect(button(view, 'Load the day').disabled).toBe(true)
    expect(banner(view)).toBeNull()
  })

  it('shows the refusal in the engine’s words and lets the owner try again', async () => {
    const engine = fake()
    engine.load.mockResolvedValue({ kind: 'refused', refusal: { reason_code: 'INVALID_SHAPE', message: 'the engine’s words', evidence: {} } })
    const view = await mount(engine)
    await say(engine, OFF)
    await type(view, 'start-capital', '99999999999999999999')
    await press(view, 'Load the day')
    expect(view.querySelector('[role="alert"]')?.textContent).toBe('the engine’s words')
    expect(button(view, 'Load the day').disabled).toBe(false)
    await press(view, 'Load the day')
    expect(engine.load).toHaveBeenCalledTimes(2)
  })

  it('says that the engine did not answer when the call failed', async () => {
    const engine = fake()
    engine.load.mockResolvedValue({ kind: 'bridge_error', message: 'x' })
    const view = await mount(engine)
    await say(engine, OFF)
    await type(view, 'start-capital', '1')
    await press(view, 'Load the day')
    expect(view.querySelector('[role="alert"]')?.textContent).toContain('did not answer')
    expect(view.textContent).not.toContain(RESTART)
  })

  it('plays a recorded day with a copy of the owner’s own', async () => {
    const engine = fake({ kind: 'answer', data: { sessions: [...SESSIONS.sessions, { session: 'r1', kind: 'RECORDED', date: '20270311' }] } })
    const view = await mount(engine)
    await say(engine, OFF)
    await act(async () => { view.querySelectorAll<HTMLInputElement>('input[name="day"]')[1]?.click(); await Promise.resolve() })
    const radios = [...view.querySelectorAll<HTMLInputElement>('input[name="runs"]')]
    expect(radios.map((radio) => [radio.checked, radio.disabled])).toEqual([[false, true], [true, false]])
    expect(view.textContent).not.toContain('This day is invented.')
    await type(view, 'start-capital', '5')
    await press(view, 'Load the day')
    expect(engine.load.mock.calls).toEqual([['r1', '5', 'OWN']])
  })

  it('says why the days cannot be listed and asks again on request', async () => {
    const engine = fake({ kind: 'refused', refusal: { reason_code: 'X', message: 'no list today', evidence: {} } })
    const view = await mount(engine)
    await say(engine, OFF)
    expect(view.textContent).toContain('no list today')
    engine.sessions.mockResolvedValue({ kind: 'answer', data: SESSIONS })
    await press(view, 'Try again')
    expect(view.querySelector('form')).not.toBeNull()
  })

  it('says that there is no day when the list is empty', async () => {
    const engine = fake({ kind: 'answer', data: { sessions: [] } })
    const view = await mount(engine)
    await say(engine, OFF)
    expect(view.textContent).toContain('There is no day that can be played.')
  })

  it('has no drawer and follows no events', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, OFF)
    expect(view.querySelector('dialog')).toBeNull()
    expect(engine.events.followed()).toBe(false)
  })

  it('says why the last day was not loaded in the engine’s words, and where to try again', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: null, not_loaded: { reason_code: 'SESSION_NOT_LOADED', message: 'why it was not', evidence: {} } })
    const alert = view.querySelector('[role="alert"]')
    expect(alert?.textContent).toBe('The day was not loaded. why it was notOpen the sample day page to try again')
    expect(alert?.querySelector('a')?.getAttribute('href')).toBe('#player')
    expect(banner(view)).toBeNull()
  })

  it('offers the sample day, but not while one is loaded or nothing is known', async () => {
    const engine = fake()
    const view = await mount(engine, <SampleDayLink />)
    expect(view.querySelector('a')).toBeNull()
    await say(engine, OFF)
    expect(view.querySelector('a')?.textContent).toBe('Try a sample day')
    await say(engine, { loaded: LOADED })
    expect([...view.querySelectorAll('a')].map((a) => a.textContent)).toEqual(['Sample day page'])
  })
})

describe('with a day loaded', () => {
  it('labels the banner from the topic, with the day, its time and its state', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: LOADED })
    expect(banner(view)?.textContent).toContain('SYNTHETIC (invented) Sample day, March 10, 2027 · 09:29:00 ET · Standing still')
    expect(banner(view)?.textContent).not.toContain('broker')
    await say(engine, { loaded: { ...LOADED, kind: 'RECORDED', playing: true, broker_unwatched: true } })
    expect(banner(view)?.textContent).toContain('RECORDED')
    expect(banner(view)?.textContent).not.toContain('SYNTHETIC')
    expect(banner(view)?.textContent).toContain('Playing Your broker is not watched.')
  })

  it('shows the figures of the run on the page and no form', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: LOADED })
    expect(view.textContent).toContain('$25,000.00')
    expect(view.textContent).toContain('The ones that come with Intellect')
    expect(view.querySelector('form')).toBeNull()
    await say(engine, { loaded: { ...LOADED, runs: 'OWN', broker_unwatched: true } })
    expect(view.textContent).toContain('A copy of your own')
    expect(view.textContent).toContain('Your broker is not watched.')
  })

  it('says what stays as it is, while a day is loaded and in every state of it, and never else', async () => {
    const stays = 'While a day is loaded, your own settings, scanners, strategies and Dry Run stay as they are. To change them, press Leave. Pages that show examples may still accept a change, but it changes nothing of yours.'
    const engine = fake()
    const view = await mount(engine)
    await say(engine, OFF)
    expect(view.textContent).not.toContain('stay as they are')
    for (const state of [{}, { playing: true }, { over: true }]) {
      await say(engine, { loaded: { ...LOADED, ...state } })
      expect(view.textContent).toContain(stays)
    }
    await say(engine, OFF)
    expect(view.textContent).not.toContain('stay as they are')
  })

  it('offers Play and Step while paused, Pause while playing, and sends exactly that', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: LOADED })
    const states = () => ['Play', 'Pause', 'Step'].map((name) => button(view, name).disabled)
    expect(states()).toEqual([false, true, false])
    await press(view, 'Play')
    await say(engine, { loaded: { ...LOADED, playing: true } })
    expect(states()).toEqual([true, false, true])
    expect(view.textContent).toContain('Pause to step.')
    await press(view, 'Pause')
    await say(engine, { loaded: LOADED })
    await press(view, 'Step')
    expect(engine.drive.mock.calls).toEqual([['PLAY'], ['PAUSE'], ['STEP']])
  })

  it('says that the day is over, offers no play, pause or step then, and keeps Leave', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: { ...LOADED, over: true, playing: true } })
    expect(banner(view)?.textContent).toContain('The day is over')
    expect(banner(view)?.textContent).not.toContain('Playing')
    for (const name of ['Play', 'Pause', 'Step']) expect(buttons(view, name)).toHaveLength(0)
    expect(view.textContent).toContain('Press Leave on the banner to go back to your own data.')
    expect(button(view, 'Leave').disabled).toBe(false)
  })

  it('sends nothing at a second press while a command is on its way', async () => {
    const engine = fake()
    let answer: (value: typeof accepted) => void = () => undefined
    engine.drive.mockImplementation(() => new Promise((resolve) => { answer = resolve }))
    const view = await mount(engine)
    await say(engine, { loaded: LOADED })
    await press(view, 'Play')
    expect(button(view, 'Play').disabled).toBe(true)
    expect(button(view, 'Leave').disabled).toBe(true)
    await press(view, 'Play')
    expect(engine.drive).toHaveBeenCalledOnce()
    await act(async () => { answer(accepted); await Promise.resolve() })
    expect(button(view, 'Play').disabled).toBe(false)
  })

  it('sends one command for two presses that come before the page is drawn again', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: LOADED })
    await act(async () => {
      button(view, 'Leave').click()
      button(view, 'Leave').click()
      await Promise.resolve()
    })
    expect(engine.leave).toHaveBeenCalledOnce()
  })

  it('leaves once, and says that the app restarts', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: LOADED })
    await press(view, 'Leave')
    await press(view, 'Leave')
    expect(engine.leave).toHaveBeenCalledOnce()
    expect(view.textContent).toContain(RESTART)
    expect(button(view, 'Play').disabled).toBe(true)
  })

  it('keeps Leave pressable after a refusal and shows the engine’s words', async () => {
    const engine = fake()
    engine.leave.mockResolvedValue({ kind: 'refused', refusal: { reason_code: 'STOP_NEEDS_CONFIRMATION', message: 'confirm first', evidence: {} } })
    const view = await mount(engine)
    await say(engine, { loaded: LOADED })
    await press(view, 'Leave')
    expect(banner(view)?.textContent).toContain('confirm first')
    expect(button(view, 'Leave').disabled).toBe(false)
  })

  it('says that figures may be old, offers no play or step then, and keeps Leave', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: LOADED }, { current: false })
    expect(banner(view)?.textContent).toContain('These figures may be old')
    expect(['Play', 'Pause', 'Step'].map((name) => button(view, name).disabled)).toEqual([true, true, true])
    expect(button(view, 'Leave').disabled).toBe(false)
    await say(engine, { loaded: LOADED }, { current: false, problem: 'why' })
    expect(banner(view)?.textContent).toContain('heard from its engine. why')
  })

  it('keeps the banner and Leave when a page breaks', async () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => undefined)
    const engine = fake()
    const Broken = (): never => { throw new Error('broken page') }
    let turn: (page: string) => void = () => undefined
    function Pages() {
      const [page, setPage] = useState('a')
      turn = setPage
      return <PageBoundary page={page}>{page === 'a' ? <Broken /> : 'the next page'}</PageBoundary>
    }
    const view = await mount(engine, <Pages />)
    await say(engine, { loaded: LOADED })
    expect(view.textContent).toContain('This page stopped working.')
    expect(button(view, 'Leave').disabled).toBe(false)
    await act(async () => { turn('b'); await Promise.resolve() })
    expect(view.textContent).toContain('the next page')
    expect(view.textContent).not.toContain('stopped working')
    quiet.mockRestore()
  })
})

describe('the events drawer', () => {
  const before = record('a', '2027-03-10T09:29:00.000-05:00', 'WARMING')
  const inStep = record('b', '2027-03-10T09:29:01.000-05:00', 'LIVE')
  const after = record('c', '2027-03-10T09:29:02.000-05:00', 'STALE')
  const at = (second: number) => ({ loaded: { ...LOADED, position: `2027-03-10T09:29:0${second}.000-05:00` } })

  it('is there only while a day is loaded, and closes', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, { loaded: LOADED })
    expect(engine.events.followed()).toBe(true)
    expect(drawer(view).hasAttribute('open')).toBe(false)
    await press(view, 'Play and events')
    expect(drawer(view).hasAttribute('open')).toBe(true)
    expect(drawer(view).getAttribute('aria-label')).toBe('Play and events · SYNTHETIC (invented)')
    await act(async () => { drawer(view).querySelector<HTMLButtonElement>('[aria-label="Close"]')?.click(); await Promise.resolve() })
    expect(drawer(view).hasAttribute('open')).toBe(false)
    await press(view, 'Show the events')
    expect(drawer(view).hasAttribute('open')).toBe(true)
    await say(engine, OFF)
    expect(view.querySelector('dialog')).toBeNull()
    expect(engine.events.followed()).toBe(false)
  })

  it('lists every event, in plain words, while no step was taken', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, at(1))
    await press(view, 'Play and events')
    expect(drawer(view).textContent).toContain('Asking for the events.')
    await told(engine, [inStep, before])
    expect(listed(view, 'The last 150 events')).toEqual(['09:29:01.000 ETFeed quality changedinstrument SPX · to LIVE', '09:29:00.000 ETFeed quality changedinstrument SPX · to WARMING'])
    expect(drawer(view).textContent).not.toContain('This step')
  })

  it('shows the events of exactly the step: after the press and up to where the day stands', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, at(0))
    await press(view, 'Play and events')
    await told(engine, [before])
    await press(drawer(view), 'Step')
    expect(drawer(view).textContent).toContain('Waiting for the step.')
    await told(engine, [after, inStep, before])
    await say(engine, at(1))
    expect(listed(view, 'Events of this step')).toEqual(['09:29:01.000 ETFeed quality changedinstrument SPX · to LIVE'])
    expect(listed(view, 'Events before this step')).toEqual(['09:29:00.000 ETFeed quality changedinstrument SPX · to WARMING'])
  })

  it('says that no record of a step has come, and shows no old event as new', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, at(1))
    await press(view, 'Play and events')
    await told(engine, [inStep, before])
    await press(drawer(view), 'Step')
    await say(engine, at(2))
    expect(drawer(view).textContent).toContain('No record of this step has come.')
    expect(listed(view, 'Events of this step')).toEqual([])
    expect(listed(view, 'Events before this step')).toHaveLength(2)
  })

  it('forgets the step at Play, and after a refused step', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, at(0))
    await press(view, 'Play and events')
    await told(engine, [before])
    await press(drawer(view), 'Step')
    await say(engine, at(1))
    await press(drawer(view), 'Play')
    expect(drawer(view).textContent).not.toContain('This step')
    engine.drive.mockResolvedValue({ kind: 'refused', refusal: { reason_code: 'X', message: 'not now', evidence: {} } })
    await press(drawer(view), 'Step')
    expect(drawer(view).textContent).not.toContain('This step')
    expect(drawer(view).querySelector('[role="alert"]')?.textContent).toBe('not now')
  })

  it('says a command’s refusal where it was pressed, once', async () => {
    const engine = fake()
    engine.drive.mockResolvedValue({ kind: 'refused', refusal: { reason_code: 'X', message: 'not now', evidence: {} } })
    const view = await mount(engine, null)
    await say(engine, at(0))
    await press(view, 'Play and events')
    await press(drawer(view), 'Play')
    expect([...view.querySelectorAll('[role="alert"]')].map((a) => a.textContent)).toEqual(['not now'])
    expect(drawer(view).textContent).toContain('not now')
  })

  it('says when the events cannot be shown, and may be old', async () => {
    const engine = fake()
    const view = await mount(engine)
    await say(engine, at(0))
    await press(view, 'Play and events')
    await act(async () => { engine.events.set({ data: { events: [] }, current: false }); await Promise.resolve() })
    expect(drawer(view).textContent).toContain('These events may be old.')
    expect(drawer(view).textContent).toContain('No events yet.')
    await act(async () => { engine.events.set({ problem: 'broke' }); await Promise.resolve() })
    expect(drawer(view).textContent).toContain('The events cannot be shown: broke')
    await press(drawer(view), 'Try again')
    expect(engine.events.retry).toHaveBeenCalledOnce()
    expect(buttons(drawer(view), 'Try again')).toHaveLength(1)
  })

  it('writes the name of a record in words', () => {
    expect(eventTitle('ConfigVersionApplied')).toBe('Config version applied')
  })
})
