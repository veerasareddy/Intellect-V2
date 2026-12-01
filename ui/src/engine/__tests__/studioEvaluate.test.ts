import { describe, expect, it } from 'vitest'
import type { Bar } from '../indicators'
import { RULES, warmupOf } from '../studio/catalogue'
import { Evaluator, frameMs, treeOf, type Feed } from '../studio/evaluate'
import { isSkipped, type Params } from '../studio/ruleKit'
import { ruleSeries } from '../studio/rules'

const SIZE = 120_000
const DAY0 = Date.UTC(2026, 10, 16, 14, 30)
/** Bars that open at the previous close and close at the given values; each carries a range of one point either side and a steady volume. */
const bars = (closes: number[], opts: { volume?: boolean; start?: number; size?: number } = {}): Bar[] => closes.map((c, i) => {
  const o = i === 0 ? c : closes[i - 1] ?? c
  const b: Bar = { t: (opts.start ?? DAY0) + i * (opts.size ?? SIZE), o, h: Math.max(o, c) + 0.5, l: Math.min(o, c) - 0.5, c, origin: 'live' }
  return opts.volume === false ? b : { ...b, v: 100 }
})
const wave = (n: number): number[] => Array.from({ length: n }, (_, i) => 100 + 6 * Math.sin(i / 7) + 3 * Math.sin(i / 2.3) + i * 0.02)
const feedOf = (b: Bar[]): Feed => ({ bars: () => b })
const closeOf = (b: Bar[], i: number): number => (b[i]?.t ?? 0) + SIZE
const leaf = (type: string, params: Params, on = 'SPY', frame = '2m') => ({ type, on, frame, params })
const all = (...items: unknown[]) => treeOf({ op: 'ALL', items })

describe('one condition over completed bars', () => {
  it('is SKIP before its warm-up and never PASS', () => {
    const b = bars(wave(40))
    const s = ruleSeries('ema_cross', { fast: 8, slow: 21, direction: 'above' }, b)
    if (isSkipped(s)) throw new Error('should be judged')
    expect(s.warmup).toBe(22)
    expect(s.values.slice(0, 21).every((v) => v === null)).toBe(true)
  })
  it('finds an EMA cross on the bar where it happens, once', () => {
    const b = bars([10, 9, 8, 7, 6, 5, 6, 8, 11, 15, 20, 26])
    const s = ruleSeries('ema_cross', { fast: 2, slow: 4, direction: 'above' }, b)
    if (isSkipped(s)) throw new Error('should be judged')
    const hits = s.values.flatMap((v, i) => (v === true ? [i] : []))
    expect(hits).toHaveLength(1)
    expect(hits[0]).toBeGreaterThan(5)
  })
  it('judges a close against a level, and a move in points over the bars named', () => {
    const b = bars([100, 101, 103, 108, 107])
    const level = ruleSeries('price_level', { relation: 'above', level: 105 }, b)
    const move = ruleSeries('price_move', { direction: 'up', points: 5, bars: 1 }, b)
    if (isSkipped(level) || isSkipped(move)) throw new Error('should be judged')
    expect(level.values).toEqual([false, false, false, true, true])
    expect(move.values).toEqual([null, false, false, true, false])
  })
  it('counts candles in a row and Heikin-Ashi candles', () => {
    const b = bars([100, 101, 102, 103, 102, 101, 100])
    const row = ruleSeries('consecutive_candles', { count: 3, colour: 'green' }, b)
    const reds = ruleSeries('consecutive_candles', { count: 3, colour: 'red' }, b)
    if (isSkipped(row) || isSkipped(reds)) throw new Error('should be judged')
    expect(row.values.map((v) => v === true)).toEqual([false, false, false, true, false, false, false])
    expect(reds.values.at(-1)).toBe(true)
  })
  it('judges an RSI cross on the two bars either side of the level', () => {
    const b = bars([10, 9, 8, 7, 8, 9, 10, 12, 14, 16, 18])
    const s = ruleSeries('rsi_cross', { length: 3, direction: 'above', level: 50 }, b)
    if (isSkipped(s)) throw new Error('should be judged')
    expect(s.values.filter((v) => v === true)).toHaveLength(1)
  })
  it('holds the opening range until a later bar opens, then judges against it', () => {
    const b = bars([100, 101, 102, 102, 99, 98, 104, 105], { start: DAY0, size: 5 * 60_000 })
    const s = ruleSeries('price_vs_orb', { minutes: 15, relation: 'above_high' }, b)
    if (isSkipped(s)) throw new Error('should be judged')
    expect(s.values.slice(0, 3)).toEqual([null, null, null])
    expect(s.values[3]).toBe(false)
    expect(s.values.at(-1)).toBe(true)
  })
  it('needs the average of the bars before for relative volume, and skips without volume', () => {
    const b = bars(wave(30)).map((x, i) => ({ ...x, v: i === 25 ? 500 : 100 }))
    const s = ruleSeries('rvol', { length: 20, multiple: 2 }, b)
    if (isSkipped(s)) throw new Error('should be judged')
    expect(s.values[25]).toBe(true)
    expect(s.values[26]).toBe(false)
    expect(isSkipped(ruleSeries('rvol', { length: 20, multiple: 2 }, bars(wave(30), { volume: false })))).toBe(true)
    expect(isSkipped(ruleSeries('vwap_relation', { relation: 'above' }, bars(wave(30), { volume: false })))).toBe(true)
  })
  it('names the conditions the simulator cannot judge yet', () => {
    const s = ruleSeries('trend_decision', { state: 'LEAN_UP' }, bars(wave(300)))
    expect(isSkipped(s) && s.skip).toContain('NOT_BUILT')
    expect(isSkipped(ruleSeries('nonsense', {}, bars(wave(5))))).toBe(true)
  })
})

describe('every catalogue rule (T-STU-006)', () => {
  const b = bars(wave(420))
  const defaults = (type: string): Params => Object.fromEntries((RULES.find((r) => r.type === type)?.params ?? []).map((p) => [p.key, p.default]))
  for (const r of RULES.filter((x) => x.type !== 'trend_decision')) {
    const params = defaults(r.type)
    it(`${r.type}: gives the same answer twice, is SKIP inside its warm-up and never reads a later bar`, () => {
      const full = ruleSeries(r.type, params, b)
      const again = ruleSeries(r.type, params, b)
      expect(again).toEqual(full)
      if (isSkipped(full)) throw new Error('should be judged')
      const warm = warmupOf(r.type, params)
      expect(full.warmup).toBe(warm)
      expect(full.values.slice(0, Math.max(0, warm - 1)).every((v) => v === null)).toBe(true)
      const cut = ruleSeries(r.type, params, b.slice(0, 300))
      if (isSkipped(cut)) throw new Error('should be judged')
      expect(cut.values).toEqual(full.values.slice(0, 300))
    })
  }
})

describe('a tree at one moment (T-STU-007)', () => {
  const b = bars([100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111])
  const up = leaf('price_level', { relation: 'above', level: 100 })
  const down = leaf('price_level', { relation: 'below', level: 100 })
  const warm = leaf('ema_relation', { fast: 8, slow: 40, relation: 'above' })
  const run = (tree: ReturnType<typeof all>, i = 11) => new Evaluator(feedOf(b)).run(tree, closeOf(b, i))
  it('passes ALL when every member passes and records each', () => {
    const r = run(all(up, up))
    expect(r.verdict).toBe('PASS')
    expect(r.recorded.map((x) => x.result)).toEqual(['PASS', 'PASS'])
  })
  it('stops ALL at the first FAIL and records the rest as NOT_EVALUATED', () => {
    const r = run(all(down, up, warm))
    expect(r.verdict).toBe('FAIL')
    expect(r.recorded.map((x) => x.result)).toEqual(['FAIL', 'NOT_EVALUATED', 'NOT_EVALUATED'])
    expect(r.recorded.map((x) => x.path)).toEqual([[0], [1], [2]])
  })
  it('makes ALL a SKIP, never a PASS, when a member lacks the bars', () => {
    const r = run(all(up, warm))
    expect(r.verdict).toBe('SKIP')
    expect(r.recorded[1]?.reason).toContain('INSUFFICIENT_BARS')
  })
  it('lets ANY pass past a SKIP, and gives SKIP when nothing passed and one was skipped', () => {
    expect(run(treeOf({ op: 'ANY', items: [warm, up] })).verdict).toBe('PASS')
    expect(run(treeOf({ op: 'ANY', items: [warm, down] })).verdict).toBe('SKIP')
    expect(run(treeOf({ op: 'ANY', items: [down, down] })).verdict).toBe('FAIL')
  })
  it('passes NOT when none is true, fails it when one is, and skips it when one is unknown', () => {
    expect(run(treeOf({ op: 'NOT', items: [down] })).verdict).toBe('PASS')
    expect(run(treeOf({ op: 'NOT', items: [up] })).verdict).toBe('FAIL')
    expect(run(treeOf({ op: 'NOT', items: [warm] })).verdict).toBe('SKIP')
  })
  it('nests groups and keeps each path', () => {
    const r = run(all(up, { op: 'ANY', items: [down, up] }))
    expect(r.verdict).toBe('PASS')
    expect(r.recorded.map((x) => x.path)).toEqual([[0], [1, 0], [1, 1]])
  })
  it('uses only bars that had closed by the moment asked', () => {
    const earlier = run(all(leaf('price_level', { relation: 'above', level: 105 })), 4)
    const later = run(all(leaf('price_level', { relation: 'above', level: 105 })), 11)
    expect([earlier.verdict, later.verdict]).toEqual(['FAIL', 'PASS'])
    expect(run(all(up), -1).verdict).toBe('SKIP')
  })
  it('is SKIP when the newest bar is stale', () => {
    const r = new Evaluator(feedOf(b)).run(all(up), closeOf(b, 11) + 10 * SIZE)
    expect(r.verdict).toBe('SKIP')
    expect(r.recorded[0]?.reason).toContain('STALE')
  })
  it('is SKIP, with the reason, for a chart the feed cannot supply', () => {
    const none: Feed = { bars: (_on, frame) => ({ skip: `FRAME_NOT_BUILT: ${frame} bars are not built.` }) }
    const r = new Evaluator(none).run(all(leaf('price_level', { relation: 'above', level: 1 }, 'SPY', '1h')), closeOf(b, 11))
    expect(r.verdict).toBe('SKIP')
    expect(r.recorded[0]?.reason).toContain('FRAME_NOT_BUILT')
  })
  it('reads the length of a time frame', () => {
    expect([frameMs('1m'), frameMs('2m'), frameMs('1h'), frameMs('1d')]).toEqual([60_000, 120_000, 3_600_000, 86_400_000])
    expect(Number.isNaN(frameMs('weekly'))).toBe(true)
  })
})
