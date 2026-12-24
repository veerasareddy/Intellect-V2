// @vitest-environment jsdom
// The mounted gate: what happens between the first render and the engine's answer.
import { act, StrictMode, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { EngineCheck } from '@/data/system'
import { EngineGate } from './EngineGate'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const STARTING = 'The app is starting…'
const APP = 'the whole app'
const match: EngineCheck = { kind: 'match' }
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
  const start = () => {
    const engine = held()
    mount(wrap(<EngineGate check={engine.check}><App /></EngineGate>))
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
