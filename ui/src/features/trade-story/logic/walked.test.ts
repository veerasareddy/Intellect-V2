// What a list of trades shows and finds.
import { describe, expect, it, vi } from 'vitest'
import type { Trade } from '@/contract/types'
import type { TradesEngine } from '@/data/trades'
import type { Asked } from '@/shared/useAsked'
import { inView } from './filters'
import { findTrade } from './search'
import { shortId } from './shortId'
import { amountSign, amountText } from './tradeWords'
import { oldAmong } from './unread'

const trade = (id: string, state: string, entry: string | null): Trade => ({ trade_id: id, state, entry_px: entry }) as unknown as Trade

describe('the views of the Trade List', () => {
  it('counts as executed what has an entry price or is completed, and nothing else', () => {
    const rows = [trade('open', 'OPEN', '3.10'), trade('planned', 'PLANNED', null), trade('given-up', 'ABANDONED', null), trade('closed', 'CLOSED_FINAL', null)]
    expect(inView(rows, 'executed').map((t) => t.trade_id)).toEqual(['open', 'closed'])
    expect(inView(rows, 'all')).toHaveLength(4)
  })
})

describe('the sign of an amount', () => {
  it('is up for a win and down for a loss, and nothing where there is no amount', () => {
    const usd = (amount: string) => ({ amount, currency: 'USD' })
    expect([amountSign(usd('12.5')), amountSign(usd('-3')), amountSign(usd('0')), amountSign(null)]).toEqual([1, -1, 0, null])
    expect([amountText(usd('12.5')), amountText(usd('-3')), amountText(null)]).toEqual(['+$12.50', '-$3.00', '—'])
  })
})

describe('which note stands over figures side by side', () => {
  const asked = (data: unknown, problem: string | null): Asked<unknown> => ({ data, problem }) as unknown as Asked<unknown>
  it('is the first one while it has no answer or is old itself, else the one that could not be asked again', () => {
    const fine = asked(1, null)
    const old = asked(1, 'no answer')
    const none = asked(null, 'no answer')
    expect(oldAmong(none, [old])).toBe(none)
    expect(oldAmong(old, [asked(1, 'other')])).toBe(old)
    expect(oldAmong(fine, [fine, old])).toBe(old)
    expect(oldAmong(fine, [none, fine])).toBe(fine)
  })
})

describe('finding a trade', () => {
  const WHOLE = '01a43053-7480-7a04-a406-694c12b17b16'
  const engine = (ids: readonly string[], more = false) => {
    const get = vi.fn((id: string) => Promise.resolve({ kind: 'answer' as const, data: { trade_id: id } }))
    const list = vi.fn(() => Promise.resolve({ kind: 'answer' as const, data: { trades: ids.map((trade_id) => ({ trade_id })), more } }))
    return { get, list, engine: { get, list } as unknown as TradesEngine }
  }

  it('asks by a whole id, and searches every day for the end the list shows', async () => {
    const whole = engine([])
    expect(await findTrade(whole.engine, `#${WHOLE}`)).toEqual({ id: WHOLE })
    expect(whole.list).not.toHaveBeenCalled()
    const short = engine([WHOLE, `${WHOLE.slice(0, -1)}0`])
    expect(await findTrade(short.engine, `#${shortId(WHOLE)}`)).toEqual({ id: WHOLE })
    expect(short.list).toHaveBeenCalledWith(expect.objectContaining({ day: null }))
    expect(short.get).not.toHaveBeenCalled()
  })

  it('says when no trade, or more than one, ends like that', async () => {
    expect(await findTrade(engine([]).engine, 'abcd1234')).toEqual({ error: 'Trade "abcd1234": no trade ends like this.' })
    expect(await findTrade(engine([], true).engine, 'abcd1234')).toEqual({ error: 'Trade "abcd1234": not among the newest trades. Paste the whole id.' })
    expect(await findTrade(engine(['a-7b16', 'b-7b16']).engine, '7b16')).toHaveProperty('error')
  })
})
