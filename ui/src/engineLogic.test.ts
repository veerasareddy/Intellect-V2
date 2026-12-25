// T-UI-056: the lint refuses rule evaluation, sizing, ledger, protection and fill logic under `ui/`.
// It runs the project's own ESLint configuration with this one rule: on planted code that is never
// written to a file, and on the tree with every comment that would switch it off ignored.
import { readdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { ESLint } from 'eslint'
import { describe, expect, it } from 'vitest'

const RULE = 'engine/no-logic'
const ROOT = fileURLToPath(new URL('..', import.meta.url))
const options: ESLint.Options = {
  cwd: ROOT,
  ruleFilter: ({ ruleId }) => ruleId === RULE,
  overrideConfig: { languageOptions: { parserOptions: { projectService: false, project: null } } },
}
const eslint = new ESLint(options)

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
    'const buy = bar.close > ema(closes, 9)',
    'function evaluateRule(rule) { return rule }', 'const crossesAbove = (a, b) => a', 'const scan = { evaluateCondition(c) { return c } }',
  ],
  sizing: [
    'const n = Math.floor(budget / (premium * 100))', 'const n = riskAmount / maxLoss', 'const n = account.capital / option.ask',
    'function positionSize(a) { return a }', 'const contractsFor = (a) => a', 'class S { computeSize() { return 1 } }',
  ],
  ledger: [
    'const pnl = (exitPrice - entryPrice) * qty', 'const v = fill.qty * fill.price', 'const v = contracts * bid', 'const avg = totalCost / filledQty',
    'let cost = premium; cost *= multiplier', 'const v = Number(f.price) * size.qty', 'const v = entry.price.valueOf() * qty',
    'function realizedPnl(f) { return f }', 'const costBasis = function (f) { return f }', 'const applyFill = (f) => f',
    'function applyFills(f) { return f }', 'const averageCost = (f) => f', 'const realizedPnL = (f) => f',
  ],
  protection: [
    'const out = bid <= stopPrice', 'const out = row.stop_loss >= row.mark', 'if (option.last < trail.floor) sell()',
    'const stop = entry * (1 - stopPct / 100)', 'function trailingStop(p) { return p }', 'const shouldExit = (p) => p', 'const trailingStops = (p) => p',
    // The form of the exits in the frozen mock (`src/engine/spreadExits.ts`).
    'const stopLossNet = plan.netEntry * (1 + sl)', 'const takeProfitNet = plan.netEntry * (1 - tp)',
  ],
  fill: [
    'const done = limit >= option.ask', 'if (option.bid > order.limit_price) fill()', 'const done = limitPrice >= mid',
    'function simulateFill(o) { return o }', 'const fillPrice = (o) => o', 'const matchOrders = (o) => o',
  ],
}

/** Every TypeScript and JavaScript file of the pages and their tests, but for the frozen mock. */
const files = ['src', 'tests']
  .flatMap((dir) => readdirSync(`${ROOT}/${dir}`, { recursive: true, encoding: 'utf8' }).map((f) => `${dir}/${f.replaceAll('\\', '/')}`)) // Windows lists with `\`
  .filter((f) => /\.(ts|tsx|js)$/.test(f) && !f.startsWith('src/engine/') && !f.startsWith('src/mock/'))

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
    'const more = strikes_vog_ready_count', 'const c = age_ms < 1000', 'const same = qty === shown.qty', 'const moved = stopPrice === bid',
    'const n = items.length > limit', 'const t = price * 100', 'const g = profit > 0', 'function sizeProblem(f) { return f }',
    'const limitExit = (id) => id', 'const stopSystem = () => 1', 'const avgCost = row.avg_cost', 'const show = row.qty > 0',
    'const label = `${price} x ${qty}`', 'const n = data.target > 0', 'const p = Math.abs(strike - atm) < step / 2',
    'const quantityFormat = (q) => q', 'function QuantityForm() { return 1 }', 'const StopPriceCell = (p) => p', 'const stopPriceText = (p) => p', 'const fillPriceText = (p) => p',
    'const n = Math.floor(price) > 0',
  ])('lets the display code %s be', async (code) => {
    expect(await findings(code)).toEqual([])
  })

  // A comment, an ignored folder or a suppression would be a second exception beside the mock.
  it('finds nothing on the tree, whatever a comment says', async () => {
    const results = await new ESLint({ ...options, allowInlineConfig: false }).lintFiles(['src', 'tests'])
    expect(results.flatMap((r) => r.messages.map((m) => `${r.filePath}:${String(m.line)} ${m.message}`))).toEqual([])
  }, 60_000)

  it('is an error for every file outside the mock', async () => {
    expect(files.length).toBeGreaterThan(100)
    const off: string[] = []
    for (const file of files) {
      const config = (await eslint.calculateConfigForFile(file)) as { rules?: Record<string, unknown[]> } | undefined
      if (config?.rules?.[RULE]?.[0] !== 2) off.push(file)
    }
    expect(off).toEqual([])
  }, 60_000)
})
