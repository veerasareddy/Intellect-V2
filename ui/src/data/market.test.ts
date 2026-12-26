import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import type { Transport } from './bridge'
import { marketEngine, type MarketEngine, type QuoteEvent } from './market'

interface Sent { readonly topic: string; readonly data: Record<string, unknown> }
interface Exchange { readonly line: { readonly op: string; readonly request?: Record<string, unknown> }; readonly answer: unknown; readonly events: readonly Sent[] }
const recorded = (name: string): Exchange[] => (JSON.parse(readFileSync(new URL(`../../tests/fixtures/sample-day-${name}.json`, import.meta.url), 'utf8')) as { exchanges: Exchange[] }).exchanges

/** An engine that answers every call with `answer`; what it was asked is kept. */
function engine(answer: unknown) {
  const calls: { command: string; args: Record<string, unknown> }[] = []
  const transport: Transport = {
    invoke: (command, args) => { calls.push({ command, args }); return Promise.resolve(answer) },
    channel: () => null,
    now: () => 0,
    randomBytes: (length) => new Uint8Array(length),
  }
  const market = marketEngine(() => true, transport)
  if (market === null) throw new Error('inside the app there is an engine')
  return { calls, market }
}

type Ask = (market: MarketEngine, request: Record<string, unknown>) => Promise<{ kind: string }>
const ASKS: Readonly<Record<string, Ask>> = {
  'market.expiries': (m, r) => m.expiries(r.symbol as string),
  'market.chain': (m, r) => m.chain(r.symbol as string, r.expiry as string),
  'market.bars': (m, r) => m.bars(r as never),
  'market.history_readiness': (m) => m.readiness(),
  'market.intelligence': (m, r) => m.intelligence(r.symbol as string),
  'market.context': (m, r) => m.context(r.symbol as string),
}

/** Every answer of the engine that the pages read, from each recording. */
const answers = ['before-the-open', 'afternoon', 'over'].flatMap((day) => recorded(day).filter((one) => one.line.op in ASKS).map((one) => ({ day, ...one })))

/** Each way to add one field that nobody knows to one object of `value`, with the place it went. */
function withOneMore(value: unknown, at = '.'): [string, unknown][] {
  if (Array.isArray(value)) return value.flatMap((one, i) => withOneMore(one, `${at}[]`).map(([place, more]): [string, unknown] => [place, value.map((old, j) => (j === i ? more : old) as unknown)]))
  if (typeof value !== 'object' || value === null) return []
  const inner = Object.entries(value).flatMap(([key, one]) => withOneMore(one, `${at}${key}.`).map(([place, more]): [string, unknown] => [place, { ...value, [key]: more }]))
  return [[at, { ...value, invented: 1 }], ...inner]
}

describe('the market queries', () => {
  it('has no engine in a browser', () => {
    expect(marketEngine(() => false)).toBeNull()
  })

  it('reads every market answer that the engine gave in the recordings', async () => {
    expect(new Set(answers.map((a) => a.line.op))).toEqual(new Set(Object.keys(ASKS)))
    for (const { day, line, answer } of answers) {
      const read = await ASKS[line.op]?.(engine(answer).market, line.request ?? {})
      expect(read, `${day} ${line.op}`).toMatchObject({ kind: 'answer' })
    }
  })

  it('takes an answer with a field it does not know, at any depth, as malformed', async () => {
    const tried = new Set<string>()
    for (const { line, answer } of answers) {
      for (const [at, more] of withOneMore(answer)) {
        // One of each place in each operation: an array's rows are read by one schema.
        const place = `${line.op} ${at}`
        if (tried.has(place)) continue
        tried.add(place)
        const read = await ASKS[line.op]?.(engine(more).market, line.request ?? {})
        expect(read, place).toMatchObject({ kind: 'bridge_error' })
      }
    }
    expect(tried.size).toBeGreaterThan(40)
  })

  it('reads every price that the engine sent on a topic, and none with a field it does not know', () => {
    const sent = ['before-the-open', 'afternoon', 'over'].flatMap((day) => recorded(day).flatMap((one) => one.events.filter((e) => e.topic.startsWith('quotes:'))))
    expect(sent.length).toBeGreaterThan(3)
    for (const message of sent) {
      for (const [data, kind] of [[message.data, 'snapshot'], [{ ...message.data, invented: 1 }, 'bridge_error']] as const) {
        const heard: QuoteEvent[] = []
        let say: (message: unknown) => void = () => undefined
        const market = marketEngine(() => true, { invoke: () => Promise.resolve(null), channel: (on) => { say = on; return null }, now: () => 0, randomBytes: (length) => new Uint8Array(length) })
        market?.followQuote(message.data.symbol as string, (event) => { heard.push(event) })
        say({ v: 1, topic: message.topic, kind: 'snapshot', seq: 0, ts_ns: 1, data })
        expect(heard[0]?.kind, message.topic).toBe(kind)
      }
    }
  })

  it('takes an answer with a field missing as malformed', async () => {
    for (const { line, answer } of answers) {
      const [first, ...rest] = Object.entries(answer as object)
      const less = Object.fromEntries(rest)
      const read = await ASKS[line.op]?.(engine(less).market, line.request ?? {})
      expect(read, `${line.op} without ${String(first?.[0])}`).toMatchObject({ kind: 'bridge_error' })
    }
  })

  it('sends each question under the name that the shell registered', async () => {
    const { calls, market } = engine(null)
    await market.expiries('SPX')
    await market.chain('SPX', '20270310')
    await market.bars({ symbol: 'SPX', tf: '5m', sessions: 1 })
    await market.readiness()
    await market.intelligence('SPX')
    await market.context('SPX')
    expect(calls.map((c) => c.command)).toEqual(['market_expiries', 'market_chain', 'market_bars', 'market_history_readiness', 'market_intelligence', 'market_context'])
    expect(calls.map((c) => c.args.request)).toEqual([{ symbol: 'SPX' },{ symbol: 'SPX', expiry: '20270310' }, { symbol: 'SPX', tf: '5m', sessions: 1 }, {}, { symbol: 'SPX' }, { symbol: 'SPX' }])
  })
})
