/**
 * KIRO-07 OPEN-1(a) — a refused section save must stop "Save & Apply".
 *
 * The backend now refuses a wealth save that would delete a model strategies
 * still reference (HTTP 400 naming the strategies). useDomainDraftEditor.save
 * toasted that error but swallowed it, so handleRestart's
 * `catch { 'Save failed — fix errors before applying' }` never ran and the
 * apply continued as if the save had succeeded.
 *
 * Source guard (vitest runs in node without a DOM): the "Save & Apply"
 * registration asks save() to rethrow, and save() rethrows only when asked —
 * the direct Save button keeps toasting without throwing.
 */
import { describe, it, expect } from 'vitest'
import * as fs from 'fs'
import * as path from 'path'

function codeOnly(src: string): string {
  return src
    .split('\n')
    .filter(line => {
      const t = line.trim()
      return !(t.startsWith('//') || t.startsWith('*') || t.startsWith('/*'))
    })
    .join('\n')
}

const src = codeOnly(
  fs.readFileSync(path.resolve(__dirname, '../components/config/ConfigPage.tsx'), 'utf8'),
)

function editorBody(): string {
  const start = src.indexOf('function useDomainDraftEditor(')
  expect(start, 'useDomainDraftEditor not found').toBeGreaterThan(-1)
  const end = src.indexOf('\nfunction ', start + 1)
  return src.slice(start, end === -1 ? undefined : end)
}

describe('ConfigPage — refused section save stops Save & Apply', () => {
  it('Save & Apply registration asks save() to rethrow', () => {
    expect(editorBody()).toContain('saveRef.current({ rethrow: true })')
  })

  it('save() accepts opts and rethrows after the toast only when opts.rethrow', () => {
    const body = editorBody()
    expect(body).toMatch(/const save = async \(opts\?: \{ rethrow\?: boolean \}\)/)
    const saveFn = body.slice(body.indexOf('const save = async'), body.indexOf('const saveRef'))
    expect(saveFn).toMatch(
      /catch \(saveError: unknown\) \{[\s\S]*showToast\('err'[\s\S]*if \(opts\?\.rethrow === true\) throw saveError/,
    )
  })
})
