/**
 * The app can never sit on a silent blank screen (users after an update, 2026-10-28).
 *
 * index.html carries a tiny inline guard that runs BEFORE the bundle:
 *  - a stale/missing JS chunk after an image update (vite:preloadError, or a
 *    <script>/<link> load error) reloads the page ONCE with a cache-buster, so the
 *    browser fetches the new index.html; a second failure does not loop;
 *  - if #root is still empty after the boot window, a visible recovery panel
 *    (what happened + Reload button) replaces the blank page.
 */
import { describe, it, expect } from 'vitest'
import * as fs from 'fs'
import * as path from 'path'
import * as vm from 'vm'

const html = fs.readFileSync(path.resolve(__dirname, '../../index.html'), 'utf8')

function guardSource(): string {
  const m = html.match(/<script id="boot-guard">([\s\S]*?)<\/script>/)
  expect(m, 'index.html has no inline boot guard').toBeTruthy()
  return m![1]
}

function sandbox(rootChildren = 0) {
  const listeners: Record<string, Array<(e: unknown) => void>> = {}
  const timers: Array<() => void> = []
  const store = new Map<string, string>()
  const root = { childElementCount: rootChildren, innerHTML: '' }
  const reloads: string[] = []
  const win: any = {
    addEventListener: (t: string, f: (e: unknown) => void) => { (listeners[t] ||= []).push(f) },
    setTimeout: (f: () => void) => { timers.push(f) },
    sessionStorage: { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v) } },
    location: { pathname: '/', hash: '#health', replace: (u: string) => reloads.push(u), reload: () => reloads.push('reload') },
    document: { getElementById: (id: string) => (id === 'root' ? root : null) },
  }
  win.window = win
  vm.createContext(win)
  vm.runInContext(guardSource(), win)
  return { win, listeners, timers, root, reloads, store }
}

describe('boot guard', () => {
  it('a stale chunk after an update reloads once with a cache-buster, never loops', () => {
    const s = sandbox()
    const fire = () => (s.listeners['vite:preloadError'] || []).forEach(f => f({ preventDefault() {} }))
    fire()
    expect(s.reloads.length).toBe(1)
    expect(s.reloads[0]).toMatch(/[?&]_r=\d+/)
    fire()
    expect(s.reloads.length, 'second failure must not reload-loop').toBe(1)
  })

  it('a failed script/stylesheet load is treated the same way', () => {
    const s = sandbox()
    ;(s.listeners['error'] || []).forEach(f => f({ target: { tagName: 'SCRIPT', src: '/assets/index-OLD.js' } }))
    expect(s.reloads.length).toBe(1)
  })

  it('an empty #root after the boot window shows a recovery panel, not a blank page', () => {
    const s = sandbox(0)
    s.timers.forEach(t => t())
    expect(s.root.innerHTML).toMatch(/Reload/)
    expect(s.root.innerHTML).toMatch(/did not finish loading/i)
  })

  it('a rendered app is left alone', () => {
    const s = sandbox(3)
    s.timers.forEach(t => t())
    expect(s.root.innerHTML).toBe('')
    expect(s.reloads.length).toBe(0)
  })
})
