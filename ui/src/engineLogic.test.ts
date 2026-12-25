// T-UI-056: the lint refuses rule evaluation, sizing, ledger, protection and fill logic under `ui/`.
// It runs the project's own ESLint configuration with this one rule on planted code that is never
// written to a file; that the tree passes is `npm run lint`.
import { readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { ESLint } from 'eslint'
import { describe, expect, it } from 'vitest'

const RULE = 'engine/no-logic'
const eslint = new ESLint({
  cwd: fileURLToPath(new URL('..', import.meta.url)),
  ruleFilter: ({ ruleId }) => ruleId === RULE,
  overrideConfig: { languageOptions: { parserOptions: { projectService: false, project: null } } },
})

/** The messages of the rule for code at this path. */
async function findings(code: string, filePath = 'src/features/options/planted.ts'): Promise<string[]> {
  const [result] = await eslint.lintText(code, { filePath })
  const messages = result?.messages ?? []
  const fatal = messages.find((m) => m.fatal === true)
  if (fatal) throw new Error(fatal.message)
  return messages.map((m) => m.message)
}

const PLANTED: Record<string, readonly string[]> = {
  'rule evaluation': [
    'const buy = vwap > ema9', 'const buy = bar.rsi < 30', 'if (30 >= latest.vix) go()', 'const up = macd <= signalLine',
    'function evaluateRule(rule) { return rule }', 'const crossesAbove = (a, b) => a', 'const scan = { evaluateCondition(c) { return c } }',
  ],
  sizing: [
    'const n = Math.floor(budget / (premium * 100))', 'const n = riskAmount / maxLoss', 'const n = account.capital / option.ask',
    'function positionSize(a) { return a }', 'const contractsFor = (a) => a', 'class S { computeSize() { return 1 } }',
  ],
  ledger: [
    'const pnl = (exitPrice - entryPrice) * qty', 'const v = fill.qty * fill.price', 'const v = contracts * bid', 'const avg = totalCost / filledQty',
    'let cost = premium; cost *= multiplier', 'const v = Number(f.price) * size.qty', 'const v = entry.price.valueOf() * qty','function realizedPnl(f) { return f }', 'const costBasis = function (f) { return f }', 'const applyFill = (f) => f',
  ],
  protection: [
    'const out = bid <= stopPrice', 'const out = row.stop_loss >= row.mark', 'if (option.last < trail.floor) sell()',
    'const stop = entry * (1 - stopPct / 100)', 'function trailingStop(p) { return p }', 'const shouldExit = (p) => p',
  ],
  fill: [
    'const done = limit >= option.ask', 'if (option.bid > order.limit_price) fill()', 'const done = limitPrice >= mid',
    'function simulateFill(o) { return o }', 'const fillPrice = (o) => o',
  ],
}

describe('the lint against engine logic (T-UI-056)', () => {
  it.each(Object.entries(PLANTED))('fails on a planted %s', async (kind, planted) => {
    for (const code of planted) expect(await findings(code), code).toEqual([expect.stringContaining(kind)])
  })

  it.each(['src/features/x/a.ts', 'src/shared/a.tsx', 'src/data/a.ts', 'src/app/a.ts', 'src/main.ts', 'tests/a.spec.ts', 'tests/replay/a.ts'])(
    'covers %s', async (path) => {
      expect(await findings('const pnl = price * qty', path)).toHaveLength(1)
    })

  it.each(['src/engine/a.ts', 'src/engine/contract/a.ts', 'src/mock/a.ts'])('leaves the frozen mock at %s alone', async (path) => {
    expect(await findings('const pnl = price * qty', path)).toEqual([])
  })

  it.each([
    'const used = (cost / capital) * 100', 'const x = (price - first) / (last - first)', 'const left = width - price',
    'const more = strikes_vog_ready_count', 'const c = age_ms < 1000', 'const same = qty === shown.qty', 'const moved = stopPrice === bid', 'const n = items.length > limit',
    'const t = price * 100', 'const g = profit > 0', 'function sizeProblem(f) { return f }', 'const limitExit = (id) => id',
    'const stopSystem = () => 1', 'const avgCost = row.avg_cost', 'const show = row.qty > 0', 'const label = `${price} x ${qty}`',
    'const n = data.target > 0', 'const p = Math.abs(strike - atm) < step / 2',
  ])('lets the display code %s be', async (code) => {
    expect(await findings(code)).toEqual([])
  })

  // A comment that switches the rule off would be a second exception beside the mock.
  it('is switched off in no file', () => {
    const root = fileURLToPath(new URL('..', import.meta.url))
    const files = ['src', 'tests'].flatMap((dir) => readdirSync(`${root}/${dir}`, { recursive: true, encoding: 'utf8' }).map((f) => `${dir}/${f}`))
      .filter((f) => /\.(ts|tsx|js)$/.test(f) && !f.startsWith('src/engine/') && !f.startsWith('src/mock/') && f !== 'src/engineLogic.test.ts')
    expect(files.length).toBeGreaterThan(100)
    expect(files.filter((f) => SWITCHES_OFF.test(readFileSync(`${root}/${f}`, 'utf8')))).toEqual([])
  })

  it.each(['// eslint-disable-next-line\n', '/* eslint-disable */', '// eslint-disable-line -- why\n', '// eslint-disable-next-line engine/no-logic\n', '/* eslint engine/no-logic: off */'])(
    'would see the comment %j', (comment) => {
      expect(SWITCHES_OFF.test(comment)).toBe(true)
    })

  it('lets a comment that switches off another rule stand', () => {
    expect(SWITCHES_OFF.test('// eslint-disable-next-line react-hooks/exhaustive-deps\n')).toBe(false)
  })
})

/** A disable comment that names no rule, or any comment that names one of this plugin. */
const SWITCHES_OFF = /eslint-disable(-next-line|-line)?[ \t]*($|\*\/|--)|eslint[^\n]*engine\//m
