/**
 * KIRO-07 OPEN-4 — Wealth Controls target the model and environment the
 * operator is looking at.
 *
 * Production defects (confirmed in code):
 *  - the panel offered a hard-coded ['WM235K','WM2310K','WM2320K'] list, so
 *    configured plans (WM231K, WM232K…) were missing and removed ones shown;
 *  - useState(currentModel) froze the target at first mount, so after the page
 *    switched model the panel still reset/adjusted the old one;
 *  - Reset/Adjust write to the engine's runtime env while the page may be
 *    viewing the other env's ladder;
 *  - the Reset card said "This will erase all progress" — false: a RESET is a
 *    ledger row, trade history and the ledger are kept.
 *
 * vitest runs in node without a DOM: renderToStaticMarkup + pure helpers +
 * a source guard.
 */
import { describe, it, expect } from 'vitest'
import { renderToStaticMarkup } from 'react-dom/server'
import * as fs from 'fs'
import * as path from 'path'
import { WealthAdjustPanel, ResetPreviewCard } from '../components/wealth/WealthAdjustPanel'

// Loaded lazily so the render tests and the source guard report assertions
// (not a module-resolution error) before the helper module exists.
const loadTargeting = () => import('../components/wealth/wealthTargeting')

const rows = [{ week: 1, trade_start: 2000, t1: 2460, t2: 3025, t3: 3722, phase: 'Foundation' }]
const noop = () => {}

function renderPanel(environment: string, viewedEnvironment: string, snapshotModel = 'WM232K'): string {
  return renderToStaticMarkup(
    <WealthAdjustPanel
      open
      availableModels={['WM231K', 'WM232K']}
      currentModel="WM232K"
      snapshotModel={snapshotModel}
      environment={environment}
      viewedEnvironment={viewedEnvironment}
      currentCapital={-5442.19}
      rows={rows}
      onSelectModel={noop}
      onClose={noop}
      onSuccess={noop}
    />,
  )
}

function submitButton(html: string): string {
  const m = html.match(/<button[^>]*>[^<]*(Apply Adjustment|Confirm Reset)[^<]*<\/button>/)
  expect(m, 'submit button not found').not.toBeNull()
  return m![0]
}

function codeOnly(src: string): string {
  return src
    .split('\n')
    .filter(line => {
      const t = line.trim()
      return !(t.startsWith('//') || t.startsWith('*') || t.startsWith('/*'))
    })
    .join('\n')
}

describe('WealthAdjustPanel — model list and target', () => {
  it('lists the configured models only and targets the page model', () => {
    const html = renderPanel('paper', 'paper')
    expect(html).toContain('WM231K')
    expect(html).toContain('WM232K')
    expect(html, 'hard-coded model list still rendered').not.toContain('WM235K')
    expect(html).not.toContain('WM2310K')
    expect(html).not.toContain('WM2320K')
    expect(html).toContain('Jump WM232K on PAPER')
    expect(submitButton(html)).not.toContain('disabled')
  })

  it('refuses a write to a ladder the operator is not viewing, and says why', () => {
    const html = renderPanel('live', 'paper')
    expect(html).toContain('Viewing the PAPER ladder')
    expect(html).toContain('Switch the view to LIVE')
    expect(submitButton(html)).toContain('disabled=""')
  })
})

describe('WealthAdjustPanel — numbers belong to the targeted model', () => {
  // Review follow-up: after a model click the panel named the new model while
  // rows/capital still came from the previous model's snapshot, with submit
  // enabled — the operator confirmed against another model's numbers.
  it('disables submit and shows none of the old numbers until the snapshot matches', () => {
    const html = renderPanel('paper', 'paper', 'WM231K')
    expect(html).toContain('Waiting for WM232K')
    expect(submitButton(html)).toContain('disabled=""')
    expect(html, "old model's milestone values still rendered").not.toContain('2,460')
  })

  it('gates the reset preview and inputs on the snapshot model', async () => {
    const { targetedSnapshot } = await loadTargeting()
    const stale = targetedSnapshot('WM231K', 'WM232K', -5442.19, rows)
    expect(stale.staleReason).toContain('WM231K')
    expect(stale.staleReason).toContain('WM232K')
    expect(stale.currentCapital).toBeNull()
    expect(stale.rows).toEqual([])
    expect(targetedSnapshot('', 'WM232K', -5442.19, rows).staleReason).toContain('WM232K')
    const fresh = targetedSnapshot('WM232K', 'WM232K', -5442.19, rows)
    expect(fresh).toEqual({ staleReason: null, currentCapital: -5442.19, rows })
  })
})

describe('ResetPreviewCard', () => {
  it('previews the RESET row and does not claim history is erased', async () => {
    const { buildResetPreview } = await loadTargeting()
    const preview = buildResetPreview(-5442.19, rows)
    expect(preview).toEqual({ from: -5442.19, to: 2000, delta: 2000 - -5442.19 })
    const html = renderToStaticMarkup(<ResetPreviewCard model="WM232K" envLabel="PAPER" preview={preview} />)
    expect(html).toContain('Reset WM232K on PAPER to Week 1')
    expect(html).toContain('5,442')
    expect(html).toContain('2,000')
    expect(html).toContain('RESET')
    expect(html).toContain('kept')
    expect(html.toLowerCase()).not.toContain('erase')
  })

  it('uses week 1 trade_start, falling back to the first row (as reset_wealth_state)', async () => {
    const { buildResetPreview } = await loadTargeting()
    expect(buildResetPreview(100, [{ week: 3, trade_start: 900 }, { week: 1, trade_start: 500 }])?.to).toBe(500)
    expect(buildResetPreview(100, [{ week: 4, trade_start: 900 }])?.to).toBe(900)
    expect(buildResetPreview(100, [])).toBeNull()
    expect(buildResetPreview(null, rows)).toBeNull()
  })
})

describe('submitWealthOp', () => {
  it('posts the targeted model', async () => {
    const { submitWealthOp } = await loadTargeting()
    const calls: unknown[][] = []
    const stubApi = {
      postWealthReset: async (m: string) => { calls.push(['reset', m]); return { ok: true } },
      postWealthAdjust: async (m: string, w: number, ms: string) => { calls.push(['adjust', m, w, ms]); return { ok: true } },
    }
    await submitWealthOp({ op: 'reset', model: 'WM232K' }, stubApi)
    await submitWealthOp({ op: 'adjust', model: 'WM231K', week: 3, milestone: 't1' }, stubApi)
    expect(calls).toEqual([['reset', 'WM232K'], ['adjust', 'WM231K', 3, 't1']])
  })
})

describe('WealthAdjustPanel source guard', () => {
  it('has no hard-coded model list and no frozen model state', () => {
    const src = codeOnly(
      fs.readFileSync(path.resolve(__dirname, '../components/wealth/WealthAdjustPanel.tsx'), 'utf8'),
    )
    expect(src).not.toContain('const MODELS')
    expect(src).not.toMatch(/useState(<string>)?\(currentModel\)/)
  })
})
