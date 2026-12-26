// @vitest-environment jsdom
// The mounted gate: what happens between the first render and the engine's answer.
import { act, StrictMode, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { CONTRACT_VERSION } from '@/contract/version'
import type { Transport } from '@/data/bridge'
import { engineCheck, startQuestion, type EngineCheck, type StartStep } from '@/data/system'
import { EngineGate } from './EngineGate'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const STARTING = 'The app is starting…'
const APP = 'the whole app'
const match: EngineCheck = { kind: 'match', engine: { build_version: '2.0.0', build_commit: 'abc1234', contract_version: 'ui-contract' } }
const mismatch: EngineCheck = {
  kind: 'mismatch', ui: 'ui-contract', engine: { build_version: '2.0.0', build_commit: 'abc1234', contract_version: 'engine-contract' },
}
const unanswered: EngineCheck = { kind: 'unanswered', ui: 'ui-contract', reason: 'The call system.version failed: ipc down' }

/** Called at every render of the app's stand-in, so "never mounted" is seen and not only "not visible". */
const rendered = vi.fn()
function App() {
  rendered()
  return <nav>{APP}</nav>
}

let container: HTMLElement
let root: Root

beforeEach(() => {
  rendered.mockClear()
  container = document.body.appendChild(document.createElement('div'))
  root = createRoot(container)
})
afterEach(() => {
  act(() => { root.unmount() })
  container.remove()
})

const mount = (node: ReactNode) => { act(() => { root.render(node) }) }
const shown = () => container.textContent

/** A check whose one answer the test gives when it chooses. */
function held() {
  let resolve: (result: EngineCheck) => void = () => undefined
  const promise = new Promise<EngineCheck>((done) => { resolve = done })
  const check = vi.fn(() => promise)
  const answer = (result: EngineCheck) => act(async () => { resolve(result); await promise })
  return { check, answer }
}

describe.each([
  ['the gate', (node: ReactNode) => node],
  ['the gate under StrictMode', (node: ReactNode) => <StrictMode>{node}</StrictMode>],
])('%s, mounted', (_name, wrap) => {
  const ready = () => Promise.resolve({ kind: 'ready' } as const)
  const start = () => {
    const engine = held()
    mount(wrap(<EngineGate check={engine.check} ask={ready}><App /></EngineGate>))
    return engine
  }

  it('shows only the starting line, with the app not mounted, while the check is pending', () => {
    const { check } = start()
    expect(check).toHaveBeenCalled()
    expect(shown()).toBe(STARTING)
    expect(rendered).not.toHaveBeenCalled()
  })

  it('replaces the starting line with the app when the answer is a match', async () => {
    const { answer } = start()
    await answer(match)
    expect(shown()).toBe(APP)
    expect(rendered).toHaveBeenCalled()
  })

  it('shows the alert with both versions, and never mounts the app, on a mismatch', async () => {
    const { answer } = start()
    await answer(mismatch)
    const alert = container.querySelector('[role="alert"]')?.textContent
    expect(alert).toContain('ui-contract')
    expect(alert).toContain('engine-contract')
    expect(shown()).not.toContain(STARTING)
    expect(rendered).not.toHaveBeenCalled()
  })

  it('shows the alert with the reason, and never mounts the app, when there is no answer', async () => {
    const { answer } = start()
    await answer(unanswered)
    expect(container.querySelector('[role="alert"]')?.textContent).toContain('ipc down')
    expect(shown()).not.toContain(STARTING)
    expect(rendered).not.toHaveBeenCalled()
  })

  it('mounts the app in the first render, with no starting line ever, when there is nothing to check', () => {
    const added: (string | null)[] = []
    const observer = new MutationObserver(() => undefined)
    observer.observe(container, { childList: true, subtree: true, characterData: true })
    mount(wrap(<EngineGate check={() => null}><App /></EngineGate>))
    for (const record of observer.takeRecords()) record.addedNodes.forEach((node) => added.push(node.textContent))
    observer.disconnect()
    expect(added).toEqual([APP])
    expect(shown()).toBe(APP)
  })
})

const CHECKING = 'Checking your data'
const UPDATING = 'Updating your data. Do not close Intellect.'
const checking: StartStep = { kind: 'waiting', step: 'CHECKING' }
const updating: StartStep = { kind: 'waiting', step: 'UPDATING' }
const ready: StartStep = { kind: 'ready' }
const failed: StartStep = { kind: 'failed', reason: 'The folder cannot be written.\nFree disk space.' }

describe.each([
  ['the gate', (node: ReactNode) => node],
  ['the gate under StrictMode', (node: ReactNode) => <StrictMode>{node}</StrictMode>],
])('%s, while the data is not ready', (_name, wrap) => {
  beforeEach(() => { vi.useFakeTimers() })
  afterEach(() => { vi.useRealTimers() })

  /** The versions match; each question about the start waits for the test's answer. */
  async function start() {
    const open: ((step: StartStep) => void)[] = []
    const ask = vi.fn(() => new Promise<StartStep>((done) => { open.push(done) }))
    const engine = held()
    mount(wrap(<EngineGate check={engine.check} ask={ask}><App /></EngineGate>))
    await engine.answer(match)
    const answer = (step: StartStep) => act(async () => { open.shift()?.(step); await Promise.resolve() })
    const pass = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms) })
    return { ask, answer, pass }
  }

  it('goes from the starting line to checking, updating and the app, which only then mounts', async () => {
    const { ask, answer, pass } = await start()
    expect(ask).toHaveBeenCalledTimes(1)
    expect(shown()).toBe(STARTING)
    const line = container.querySelector('[role="status"]')
    expect(line).not.toBeNull()
    for (const [step, words] of [[checking, CHECKING], [updating, UPDATING]] as const) {
      await answer(step)
      expect(shown()).toBe(words)
      expect(container.querySelector('[role="status"]')).toBe(line)
      await pass(500)
    }
    expect(rendered).not.toHaveBeenCalled()
    await answer(ready)
    expect(shown()).toBe(APP)
    await pass(60_000)
    expect(ask).toHaveBeenCalledTimes(3)
    expect(vi.getTimerCount()).toBe(0)
  })

  /** Every change in the window from here on; the returned function ends it and gives them. */
  function watch() {
    const seen: MutationRecord[] = []
    const observer = new MutationObserver((records) => { seen.push(...records) })
    observer.observe(container, { childList: true, subtree: true, characterData: true, attributes: true })
    return () => {
      seen.push(...observer.takeRecords())
      observer.disconnect()
      return seen
    }
  }

  it('shows no other text on the way to an answer that is ready at once', async () => {
    const changes = watch()
    const { answer } = await start()
    await answer(ready)
    const written = changes().flatMap((record) => (record.type === 'characterData'
      ? [record.target.textContent] : Array.from(record.addedNodes, (node) => node.textContent)))
    expect(written).toEqual([STARTING, APP])
  })

  it('leaves the line untouched when the same answer comes again, so it is not said again', async () => {
    const { answer, pass } = await start()
    const changes = watch()
    await answer(checking)
    for (let i = 0; i < 3; i += 1) {
      await pass(500)
      await answer(checking)
    }
    expect(changes()).toHaveLength(1) // the starting line became "Checking your data", once
  })

  it('asks one question at a time, and again 500 ms after each answer', async () => {
    const { ask, answer, pass } = await start()
    await pass(3_600_000) // an update takes as long as it takes: no limit, no second question
    expect(ask).toHaveBeenCalledTimes(1)
    expect(shown()).toBe(STARTING)
    await answer(updating)
    await pass(499)
    expect(ask).toHaveBeenCalledTimes(1)
    await pass(1)
    expect(ask).toHaveBeenCalledTimes(2)
    await pass(3_600_000)
    expect(ask).toHaveBeenCalledTimes(2)
    expect(shown()).toBe(UPDATING)
  })

  it.each([['at once', []], ['after checking', [checking]]] as const)('shows a failed start %s, and asks no more', async (_when, before) => {
    const { ask, answer, pass } = await start()
    for (const step of before) {
      await answer(step)
      await pass(500)
    }
    await answer(failed)
    expect(container.querySelector('[role="alert"] p')?.textContent).toBe('The folder cannot be written.\nFree disk space.')
    expect(container.querySelector('h1')?.textContent).toBe('The app cannot start')
    await pass(60_000)
    expect(ask).toHaveBeenCalledTimes(before.length + 1)
    expect(vi.getTimerCount()).toBe(0)
    expect(rendered).not.toHaveBeenCalled()
  })

  /** The shell rejects with a bare value, not with an error. */
  const rejectAs = (value: unknown): never => { throw value }

  /** The gate on a shell that rejects one of the two questions with `rejection`. */
  async function rejecting(rejected: string, rejection: unknown) {
    const calls: string[] = []
    const transport: Transport = {
      invoke: (command) => {
        calls.push(command)
        return new Promise((resolve) => {
          if (command === rejected.replace('.', '_')) rejectAs(rejection)
          resolve({ build_version: '2.0.0', build_commit: 'c', contract_version: CONTRACT_VERSION })
        })
      },
      channel: () => null,
      now: () => 0,
      randomBytes: (length) => new Uint8Array(length),
    }
    const check = engineCheck(() => true, transport)
    const ask = startQuestion(transport)
    mount(wrap(<EngineGate check={check} ask={ask}><App /></EngineGate>))
    await act(async () => { await vi.advanceTimersByTimeAsync(60_000) })
    expect(rendered).not.toHaveBeenCalled()
    return calls
  }

  it.each([
    ['system.version', ['system_version']],
    ['system.status', ['system_version', 'system_status']],
  ])('shows the reason, whole, when %s is rejected for a failed start, and asks no more', async (rejected, asked) => {
    const reason = 'Another Intellect process holds the data.\nEnd it, then open Intellect again.'
    expect(await rejecting(rejected, { start_failed: reason })).toEqual(asked)
    expect(container.querySelector('h1')?.textContent).toBe('The app cannot start')
    expect(container.querySelector('[role="alert"] p')?.textContent).toBe(reason)
    expect(container.querySelector('dl')).toBeNull()
  })

  it('keeps the view of the versions when Tauri itself rejects system.status', async () => {
    expect(await rejecting('system.status', 'Command system_status not found')).toEqual(['system_version', 'system_status'])
    expect(container.querySelector('h1')?.textContent).toBe('The app cannot start: the engine did not answer')
    // system.version has answered, so what it said stands in the table.
    expect(Array.from(container.querySelectorAll('dd'), (value) => value.textContent)).toEqual([CONTRACT_VERSION, CONTRACT_VERSION, '2.0.0', 'c'])
    expect(shown()).toContain('Command system_status not found')
    expect(shown()).toContain('Quit Intellect with its icon in the menu bar or system tray, then open it again. If you see this again, install the app again.')
  })

  it('ends its timer when the screen goes away', async () => {
    const { ask, answer } = await start()
    await answer(checking)
    expect(vi.getTimerCount()).toBe(1)
    mount(null)
    expect(vi.getTimerCount()).toBe(0)
    expect(ask).toHaveBeenCalledTimes(1)
  })

  it('starts no timer for an answer that comes after the screen has gone', async () => {
    const { answer } = await start()
    mount(null)
    await answer(checking)
    expect(vi.getTimerCount()).toBe(0)
  })

  it('asks nothing about the start when the versions differ, or when the screen is gone by then', async () => {
    for (const result of [mismatch, unanswered]) {
      const ask = vi.fn(() => Promise.resolve(ready))
      const engine = held()
      mount(wrap(<EngineGate key={result.kind} check={engine.check} ask={ask}><App /></EngineGate>))
      await engine.answer(result)
      expect(ask).not.toHaveBeenCalled()
    }
    const ask = vi.fn(() => Promise.resolve(ready))
    const engine = held()
    mount(wrap(<EngineGate key="gone" check={engine.check} ask={ask}><App /></EngineGate>))
    mount(null)
    await engine.answer(match)
    expect(ask).not.toHaveBeenCalled()
  })
})
