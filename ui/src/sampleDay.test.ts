// The recordings of the sample day, for the tests of the pages that will show it: each answers what a
// page asks for, and holds the state that its name says.
import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import type { FeedHealth, Intelligence, MarketContext, OptionChain } from '@/contract/types'
import { createReplay, readRecording } from '../tests/replay/replay'

/** After the sign-in, before which the engine answers nothing about the market. */
function signedIn(name: string) {
  const file = new URL(`../tests/fixtures/${name}.json`, import.meta.url)
  const replay = createReplay(readRecording(JSON.parse(readFileSync(file, 'utf8'))))
  const read = (command: string, request: object) => {
    const reply = replay.call(command, request)
    if (reply === null) throw new Error(`${name} has no answer: ${replay.misses.join()}`)
    return reply.answer
  }
  expect(replay.call('market_feed_health', {})).toBeNull()
  read('session_login', { command_id: 'a', idempotency_key: 'b', body: { password: 'typed by the page' } })
  const spx = { symbol: 'SPX' }
  return {
    feeds: (read('market_feed_health', {}) as FeedHealth).instruments.map((it) => `${it.symbol} ${it.quality}`),
    chain: read('market_chain', { ...spx, expiry: '20270310' }) as OptionChain,
    lean: (read('market_intelligence', spx) as Intelligence).moxy.lean,
    context: read('market_context', spx) as MarketContext,
  }
}

const SERVED = ['SPX LIVE', 'SPY DOWN', 'QQQ DOWN', 'VIX LIVE']

describe('the recordings of the sample day', () => {
  it('before the open: the prices of today and no aggregate yet, with the reason', () => {
    const { feeds, chain, lean, context } = signedIn('sample-day-before-the-open')
    expect([feeds, chain.quality]).toEqual([SERVED, 'LIVE'])
    expect(lean).toHaveProperty('unknown')
    expect(context.moxy_calls).toBeNull()
  })

  it('in the afternoon: every figure that the day can have', () => {
    const { feeds, chain, lean, context } = signedIn('sample-day-afternoon')
    expect([feeds, chain.quality]).toEqual([SERVED, 'LIVE'])
    expect(lean).toHaveProperty('value')
    expect(context.moxy_calls).not.toBeNull()
  })

  it('when the day is over: every feed is down, and the last prices stay', () => {
    const { feeds, chain, lean, context } = signedIn('sample-day-over')
    expect([feeds, chain.quality]).toEqual([['SPX DOWN', 'SPY DOWN', 'QQQ DOWN', 'VIX DOWN'], 'DOWN'])
    expect(chain.spot).not.toBeNull()
    expect(lean).toHaveProperty('unknown')
    expect(context.expected_move).toBeNull()
  })
})
