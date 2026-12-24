import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import type { EngineCheck } from '@/data/system'
import { App } from './App'
import { EngineGate, GateView } from './EngineGate'

const start = vi.hoisted(() => ({ checkEngine: vi.fn<() => Promise<unknown> | null>() }))
vi.mock('@/data/system', async (original) => ({ ...await original<object>(), checkEngine: start.checkEngine }))

const app = <nav>the whole app</nav>
const view = (result: EngineCheck | null) => renderToStaticMarkup(<GateView result={result}>{app}</GateView>)
const text = (markup: string) => markup.replace(/<[^>]+>/g, '\n').split('\n').filter(Boolean)
const never = () => new Promise<EngineCheck>(() => undefined)

const mismatch: EngineCheck = {
  kind: 'mismatch', ui: 'ui-contract', engine: { build_version: '2.0.0', build_commit: 'abc1234', contract_version: 'engine-contract' },
}

describe('what the gate shows', () => {
  it('shows the app, unchanged, when the versions match', () => {
    expect(view({ kind: 'match' })).toBe(renderToStaticMarkup(app))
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
      'The app cannot start: its two parts could not be checked',
      'The call system.version failed: ipc down',
      'Contract version of the screens', 'ui-contract',
      'Contract version of the engine', '—',
      'Engine build version', '—',
      'Engine build commit', '—',
      'To fix this, install the app again.',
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
