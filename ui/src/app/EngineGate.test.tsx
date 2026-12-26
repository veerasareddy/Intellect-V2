import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import type { EngineCheck, StartStep } from '@/data/system'
import { App } from './App'
import { EngineGate, GateView } from './EngineGate'

const start = vi.hoisted(() => ({ checkEngine: vi.fn<() => Promise<unknown> | null>() }))
vi.mock('@/data/system', async (original) => ({ ...await original<object>(), checkEngine: start.checkEngine }))

const app = <nav>the whole app</nav>
type Seen = Exclude<EngineCheck, { kind: 'match' }> | StartStep
const view = (result: Seen | null) => renderToStaticMarkup(<GateView result={result}>{app}</GateView>)
const text = (markup: string) => markup.replace(/<[^>]+>/g, '\n').split('\n').filter(Boolean)
const never = () => new Promise<EngineCheck>(() => undefined)

const mismatch: EngineCheck = {
  kind: 'mismatch', ui: 'ui-contract', engine: { build_version: '2.0.0', build_commit: 'abc1234', contract_version: 'engine-contract' },
}

describe('what the gate shows', () => {
  it('shows the app, unchanged, when the data is ready', () => {
    expect(view({ kind: 'ready' })).toBe(renderToStaticMarkup(app))
  })

  it.each([
    ['CHECKING', 'Checking your data'],
    ['UPDATING', 'Updating your data. Do not close Intellect.'],
  ] as const)('shows exactly one sentence, as a status, while the data is %s', (step, sentence) => {
    const markup = view({ kind: 'waiting', step })
    expect(text(markup)).toEqual([sentence])
    expect(markup).toMatch(/^<p [^>]*role="status"/)
  })

  it('shows the reason of a failed start as an alert, whole, with its line breaks and no table', () => {
    const reason = 'The data folder cannot be written.\nFree disk space, then open the app again.'
    const markup = view({ kind: 'failed', reason })
    expect(markup).toMatch(/^<div [^>]*role="alert"/)
    expect(markup.replace(/<[^>]+>/g, '|').split('|').filter(Boolean)).toEqual(['The app cannot start', reason])
    expect(markup).not.toMatch(/<dl|the whole app|<nav|<button|<a /)
  })

  it('ends a reason of the page’s own with what to do', () => {
    const markup = view({ kind: 'failed', reason: 'Intellect could not read from its engine whether it has started.', advise: true })
    expect(text(markup)).toEqual([
      'The app cannot start',
      'Intellect could not read from its engine whether it has started.',
      'Quit Intellect with its icon in the menu bar or system tray, then open it again. If you see this again, install the app again.',
    ])
  })

  it('shows one quiet line and nothing of the app before the answer', () => {
    const markup = view(null)
    expect(text(markup)).toEqual(['The app is starting…'])
    expect(markup).toContain('role="status"')
    expect(markup).not.toContain('<nav')
  })

  it('shows only an alert with both contract versions and the build when they differ', () => {
    const markup = view(mismatch)
    expect(markup).toMatch(/^<div [^>]*role="alert"/)
    expect(text(markup)).toEqual([
      'The app cannot start: its two parts do not match',
      'Contract version of the screens', 'ui-contract',
      'Contract version of the engine', 'engine-contract',
      'Engine build version', '2.0.0',
      'Engine build commit', 'abc1234',
      'To fix this, install the app again.',
    ])
    expect(markup).not.toMatch(/the whole app|<nav|<button|<a /)
  })

  it('shows "—" for a value the engine left empty', () => {
    const empty: EngineCheck = { kind: 'mismatch', ui: 'ui-contract', engine: { build_version: '', build_commit: '', contract_version: '' } }
    expect(text(view(empty)).filter((line) => line === '—')).toHaveLength(3)
  })

  it('shows only an alert with the reason, and "—" for what is unknown, when there is no answer', () => {
    const markup = view({ kind: 'unanswered', ui: 'ui-contract', reason: 'The call system.version failed: ipc down' })
    expect(markup).toMatch(/^<div [^>]*role="alert"/)
    expect(text(markup)).toEqual([
      'The app cannot start: the engine did not answer',
      'The call system.version failed: ipc down',
      'Contract version of the screens', 'ui-contract',
      'Contract version of the engine', '—',
      'Engine build version', '—',
      'Engine build commit', '—',
      'Quit Intellect with its icon in the menu bar or system tray, then open it again. If you see this again, install the app again.',
    ])
    expect(markup).not.toMatch(/the whole app|<nav|<button|<a /)
  })
})

describe('the gate at its first render', () => {
  it('is the app itself when there is nothing to check (a browser)', () => {
    expect(renderToStaticMarkup(<EngineGate check={() => null}>{app}</EngineGate>)).toBe(renderToStaticMarkup(app))
  })

  it('is the starting line while the engine has not answered', () => {
    expect(renderToStaticMarkup(<EngineGate check={never}>{app}</EngineGate>)).toBe(view(null))
  })

  it('wraps everything the app renders, so no page, sidebar or banner mounts before a match', () => {
    start.checkEngine.mockReturnValue(never())
    expect(renderToStaticMarkup(<App />)).toBe(view(null))
  })
})
