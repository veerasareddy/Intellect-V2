/**
 * Login page shows only true things (operator, 2026-10-31).
 *
 * A user-side check of the published v1.2.523 image found:
 *   - the footer said "v1.0.0": App.tsx passed a hardcoded version="1.0.0" and the
 *     LoginPage default was '1.0.0', so every release showed the same wrong number.
 *   - the top ticker tape showed made-up market moves: TICK_SYMS with
 *     Math.random() percentages on every load, and its flex items shrank to one
 *     character each ("I▼ S▲ ..."). A trading app must not display invented prices.
 *
 * Now the footer shows the version the backend reports (/api/system/app-version, the
 * same probe useVersionWatch already runs), nothing while it is unknown, and the fake
 * ticker is gone.
 */
import { describe, it, expect } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { formatVersionLabel } from '../pages/LoginPage'

const src = (p: string) => readFileSync(resolve(__dirname, '..', p), 'utf8')

describe('login page version label', () => {
  it('shows the backend version with a single v', () => {
    expect(formatVersionLabel('v1.2.523')).toBe('v1.2.523')
    expect(formatVersionLabel('1.2.523')).toBe('v1.2.523')
  })

  it('shows nothing while the version is unknown, never a made-up number', () => {
    expect(formatVersionLabel(undefined)).toBe('')
    expect(formatVersionLabel(null)).toBe('')
    expect(formatVersionLabel('  ')).toBe('')
  })

  it('App passes the version the backend reports, not a hardcoded one', () => {
    const app = src('app/App.tsx')
    expect(app).not.toMatch(/<LoginPage[^>]*version="/)
    expect(app).toMatch(/<LoginPage[^>]*version=\{currentVersion/)
  })

  it('LoginPage has no hardcoded default version', () => {
    expect(src('pages/LoginPage.tsx')).not.toMatch(/version\s*=\s*'1\.0\.0'/)
  })
})

describe('login page market strip', () => {
  it('does not invent market data', () => {
    const page = src('pages/LoginPage.tsx')
    expect(page).not.toMatch(/Math\.random\(\)\s*\*\s*4/)
    expect(page).not.toContain('TopTicker')
  })
})
