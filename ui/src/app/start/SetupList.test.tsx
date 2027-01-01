// @vitest-environment jsdom
// The set-up list of 25 §2 (T-UI-010): its lines read served state, the choice goes to the engine as
// `owner.finish_setup`, and the page stores nothing of it. Answers are written in the form of the contract.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Definitions, Mode, StudioTemplates } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import type { OwnerEngine } from '@/data/owner'
import type { StudioEngine } from '@/data/studioEngine'
import type { TopicCopy } from '@/data/topics'
import { SetupList } from './SetupList'
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
const MODE: Mode = {
  environment: 'paper', dry_run: { paper: false, live: true }, manual_route: { paper: 'ACCOUNT', live: 'SIM' },
  kill_switch: false, automated_book: 'PAPER',
}
const copy = (data: Mode | null): TopicCopy<Mode> => {
  const held = { data, current: data !== null, problem: null }
  return { get: () => held, subscribe: () => () => undefined, retry: () => undefined }
}
const template = (name: string, definition: string | null) => ({ template: name, kind: 'SCANNER' as const, name, reads: ['SPX'], listens_to: [], definition })
const answer = <T,>(data: T): Promise<Answer<T>> => Promise.resolve({ kind: 'answer', data })
function studio(templates: StudioTemplates['templates'], definitions: string[]): StudioEngine {
  const list: Definitions = { definitions: definitions.map((id) => ({ id, kind: 'SCANNER', name: id, state: 'DRAFT', version: 0, draft_version: 1, live_approved: null, open_trades: null, sentence: '', problem: null })) }
  return { templates: () => answer({ templates }), list: () => answer(list) } as unknown as StudioEngine
}
const finish = vi.fn<OwnerEngine['finishSetup']>()
const leave = vi.fn()
let container: HTMLElement
let root: Root
beforeEach(() => {
  finish.mockReset()
  finish.mockImplementation(() => answer({ command_id: 'c' }))
  leave.mockReset()
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})
afterEach(() => {
  act(() => { root.unmount() })
  container.remove()
})
const settle = () => new Promise((resolve) => { setTimeout(resolve) })
async function show(options: { studio?: StudioEngine | null; mode?: Mode | null } = {}) {
  const engine = { finishSetup: finish } as unknown as OwnerEngine
  act(() => { root.render(<SetupList engine={engine} studio={options.studio ?? null} mode={copy(options.mode === undefined ? MODE : options.mode)} onLeave={leave} />) })
  await act(settle)
}
const text = () => container.textContent
const press = async (name: string) => {
  const target = [...container.querySelectorAll('button')].find((b) => b.textContent === name)
  await act(async () => { target?.click(); await settle() })
}
describe('the set-up list', () => {
  it('has the lines of M1 only, each optional, and no username or password field', async () => {
    await show()
    const names = [...container.querySelectorAll('li')].map((li) => li.querySelector('span')?.textContent)
    expect(names).toEqual(['Try a sample day', 'Install the starter templates'])
    expect(container.querySelector('input[type="password"], input[type="text"]')).toBeNull()
    expect(container.querySelector('h1')?.textContent).toBe('Set up Intellect')
  })
  it('opens the session player and the Studio, and leaves the list at the link', async () => {
    await show()
    const links = [...container.querySelectorAll('a')]
    expect(links.map((a) => a.getAttribute('href'))).toEqual(['#player', '#config?section=studio'])
    act(() => { links[1]?.click() })
    expect(leave).toHaveBeenCalledTimes(1)
    expect(finish).not.toHaveBeenCalled()
  })
  it.each([
    ['holds one made from a template', [template('a', 'sc_1')], ['sc_1'], 'Done'],
    ['holds none made from a template', [template('a', null)], ['sc_9'], 'Not done'],
    ['names a definition it no longer holds', [template('a', 'sc_1')], [], 'Not done'],
  ])('shows the template line as it is when the Studio %s', async (_name, templates, definitions, shown) => {
    await show({ studio: studio(templates, definitions) })
    expect(container.querySelectorAll('li')[1]?.textContent).toContain(shown)
  })
  it('shows "—" for the template line while the Studio has not answered', async () => {
    await show({ studio: null })
    expect(container.querySelectorAll('li')[1]?.textContent).toContain('—')
  })
  it('says the environment and the live Dry Run as the engine does, and "—" when it has not said', async () => {
    await show()
    const facts = () => [...container.querySelectorAll('dt, dd')].map((one) => one.textContent)
    expect(facts()).toEqual(['Environment', 'paper', 'Live Dry Run', 'ON'])
    await show({ mode: null })
    expect(facts()).toEqual(['Environment', '—', 'Live Dry Run', '—'])
  })
  it('sends show_again true at "Go to the Dashboard" and leaves when the engine accepts', async () => {
    await show()
    await press('Go to the Dashboard')
    expect(finish).toHaveBeenCalledWith(true)
    expect(leave).toHaveBeenCalledTimes(1)
  })
  it('sends show_again false once "Do not show this again" is ticked', async () => {
    await show()
    const box = container.querySelector<HTMLInputElement>('input[type="checkbox"]')
    expect(box?.checked).toBe(false)
    await act(async () => { box?.click(); await settle() })
    await press('Go to the Dashboard')
    expect(finish).toHaveBeenCalledWith(false)
  })
  it('stays and says why when the engine refuses, and sends again at the next press', async () => {
    finish.mockImplementationOnce(() => Promise.resolve({ kind: 'refused', refusal: { reason_code: 'HALTED_RESUME_REQUIRED', message: 'The journal cannot commit.', evidence: {} } }))
    await show()
    await press('Go to the Dashboard')
    expect(container.querySelector('[role="alert"]')?.textContent).toBe('The journal cannot commit. (HALTED_RESUME_REQUIRED)')
    expect(leave).not.toHaveBeenCalled()
    await press('Go to the Dashboard')
    expect(finish).toHaveBeenCalledTimes(2)
    expect(leave).toHaveBeenCalledTimes(1)
    expect(text()).not.toContain('journal cannot commit')
  })
  it('stays and says why when the engine gives no answer', async () => {
    finish.mockImplementationOnce(() => Promise.resolve({ kind: 'bridge_error', message: 'The engine did not answer' }))
    await show()
    await press('Go to the Dashboard')
    expect(container.querySelector('[role="alert"]')?.textContent).toBe('The engine did not answer')
    expect(leave).not.toHaveBeenCalled()
  })
})
