// How a trade was bought and how it ended, over events in the form of the contract.
import { describe, expect, it } from 'vitest'
import type { Fact, JournalEvent, Receipt, Trade } from '@/contract/types'
import { viewOf } from '@/shared/study/engineStudy'
import { priceNumber, priceText } from '../logic/values'
import { cardsOf } from './cards'
import { expiredAs, expiryOf, managementChanges, ownerManages } from './ending'
import { spansOf } from './spans'
import { factLines, stepsOf } from './steps'

const word = (name: string, value: string): Fact => ({ name, value: { kind: 'TEXT', value } })
const qty = (value: string): Fact => ({ name: 'qty', value: { kind: 'QTY', value } })
const px = (name: string, value: string): Fact => ({ name, value: { kind: 'PRICE', value } })
const event = (second: number, name: string, order: string | null, facts: Fact[] = []): JournalEvent =>
  ({ event_id: `${name}-${String(second)}`, at: `2027-03-10T09:45:${String(second).padStart(2, '0')}.000-05:00`, event: name, trade_id: 't', order_id: order, facts, reject: null })

const usd = (amount: string) => ({ amount, currency: 'USD' })
const trade = { trade_id: 't', closed: '2027-03-10T09:45:40-05:00', exit_reason: 'FILL_PROTECTION', entry_px: '4.70', exit_px: '5.875', hold_s: 30, net: usd('116'), receipt: null } as unknown as Trade
const figures = { gross: usd('120'), fees: usd('4'), fees_estimated: usd('0'), net: usd('116'), premium: usd('470'), return_on_premium_pct: '0.2468' }
const receipt = (revision: number, net: string): Receipt => ({ revision, status: 'FINAL', figures: { ...figures, net: usd(net) } }) as unknown as Receipt

const bought: JournalEvent[] = [
  event(0, 'OrderCreated', 'e', [word('role', 'ENTRY'), px('limit_px', '4.70')]),
  event(2, 'OrderAcked', 'e'),
  event(3, 'ExecutionConfirmed', 'e', [word('side', 'BUY'), qty('1'), px('px', '4.70')]),
  event(4, 'AllocationChanged', null, [word('policy', 'SYSTEM_MANAGED'), qty('1'), { name: 'open_qty', value: { kind: 'QTY', value: '1' } }]),
  event(5, 'OrderCreated', 'p', [word('role', 'PROTECT'), px('limit_px', '5.875')]),
  event(6, 'OrderAcked', 'p'),
]
const sold: JournalEvent[] = [
  ...bought,
  event(30, 'ExecutionConfirmed', 'p', [word('side', 'SELL'), qty('1'), px('px', '5.875')]),
  event(31, 'AllocationChanged', null, [word('policy', 'SYSTEM_MANAGED'), { name: 'open_qty', value: { kind: 'QTY', value: '0' } }]),
  event(32, 'ReceiptIssued', null),
]
const cards = (events: readonly JournalEvent[], of: Trade = trade, receipts: readonly Receipt[] = [receipt(1, '116')]) =>
  cardsOf({ events, trade: of, currency: 'USD' }, null, receipts)
const card = (all: ReturnType<typeof cards>, key: string) => all.find((c) => c.key === key)
const chips = (all: ReturnType<typeof cards>, key: string) => Object.fromEntries(card(all, key)?.chips.map((c) => [c.label, c.value]) ?? [])

describe('a price', () => {
  it('is a number or the word the engine writes, and never NaN', () => {
    expect(priceText('MKT', 'USD')).toBe('Market')
    expect(priceText('MKT', null)).toBe('Market')
    expect(priceText('NEW_WORD', 'USD')).toBe('New word')
    expect([priceNumber('MKT'), priceNumber(null), priceNumber(''), priceNumber('4.70'), priceNumber('-0.5')]).toEqual([null, null, null, 4.7, -0.5])
  })

  it('keeps every decimal the engine gives', () => {
    expect([priceText('5.875', 'USD'), priceText('5.8750', 'USD'), priceText('5.9', 'USD'), priceText('5.875', null)]).toEqual(['$5.875', '$5.875', '$5.90', '5.875'])
  })

  // `terms()` of the engine writes the side, the count and the limit price, which is "MKT" for a market order.
  it('reads each word the terms of an order can hold, on every part of the story', () => {
    const market = [word('side', 'SELL'), qty('1'), word('limit_px', 'MKT')]
    expect(factLines(market, 'USD').map((l) => l.value)).toEqual(['Sell', '1', 'Market'])
    expect(factLines([word('side', 'BUY')], 'USD').map((l) => l.value)).toEqual(['Buy'])
    const events = [...bought, event(20, 'OrderCreated', 'x', [word('role', 'EXIT'), ...market]), event(21, 'OrderAcked', 'x', market)]
    const told = JSON.stringify([cards(events), stepsOf(events, null, 'USD')])
    expect(told).toContain('"Market"')
    expect(told).not.toContain('NaN')
  })

  it('leaves a fill without a number out of the charts', () => {
    const study = { trade: { contract: null, other_contract: 'x', exit_reason: null, net: null }, vog: null, shield: null, target_pct: null, currency: 'USD', time_zone: 'America/New_York', trigger: null, charts: null }
    const fill = { at: '2027-03-10T09:45:00-05:00', side: 'BUY', qty: '1', instrument_px: null }
    const view = viewOf({ ...study, fills: [{ ...fill, px: 'MKT' }, { ...fill, px: '4.70' }] } as unknown as Parameters<typeof viewOf>[0])
    expect(view.fills.map((f) => f.price)).toEqual([4.7])
  })
})

describe('a trade that was bought and sold', () => {
  it('says on the entry what it got: the average price and how long the fill took', () => {
    expect(chips(cards(sold), 'ENTRY')).toMatchObject({ 'Average fill': '$4.70', 'First fill after': '3.00 s' })
    const twice = [...bought, event(9, 'ExecutionConfirmed', 'e', [word('side', 'BUY'), qty('1'), px('px', '4.70')])]
    expect(chips(cards(twice), 'ENTRY')).toMatchObject({ 'Last fill after': '9.00 s' })
    expect(chips(cards(bought.slice(0, 2)), 'ENTRY')).not.toHaveProperty('Average fill')
  })

  it('has its closing card when the target fills, with the figures of the latest receipt however they are listed', () => {
    const all = cards(sold, trade, [receipt(2, '118'), receipt(1, '116')])
    expect(card(all, 'closed')).toMatchObject({ title: 'Target hit', tone: 'ok' })
    expect(chips(all, 'closed')).toMatchObject({ Reason: 'Target', 'Average exit': '$5.875', 'Open quantity': '0', 'Net P&L': '+$118.00', Return: '24.7%', Held: '0m 30s' })
    expect(card(all, 'closed')?.math).toHaveLength(1)
    expect(chips(all, 'receipt')).toMatchObject({ Revision: '2' })
  })

  it('names another end by its reason, and has no closing card while the trade is not over', () => {
    expect(card(cards(sold, { ...trade, exit_reason: 'HARD_STOP', net: usd('-5') }), 'closed')).toMatchObject({ title: 'Hard stop', tone: 'bad' })
    expect(card(cards(bought, { ...trade, closed: null }), 'closed')).toBeUndefined()
    expect(card(cards(bought, { ...trade, exit_reason: null }), 'closed')).toBeUndefined()
  })

  it('says that an option expired worthless, on the closing card and in its step', () => {
    const expiry = event(40, 'ExecutionConfirmed', 'p', [word('outcome', 'WORTHLESS'), qty('1')])
    const events = [...bought, expiry]
    expect(expiryOf(expiry)).toBe('Expired worthless')
    expect(expiredAs(events)).toBe('Expired worthless')
    expect(expiredAs(bought)).toBeNull()
    expect(card(cards(events, { ...trade, exit_reason: null }), 'closed')).toMatchObject({ title: 'Expired worthless' })
    expect(card(cards(events), 'PROTECT')?.math).toEqual([])
    expect(stepsOf(events, null, 'USD').at(-1)?.title).toBe('Expired worthless')
  })

  it('shows the time between the records it has, and no span that lacks an end', () => {
    expect(spansOf(sold).map((s) => [s.label, s.ms])).toEqual([
      ['Entry order to acknowledged', 2000], ['Acknowledged to first fill', 1000], ['First fill to protection acknowledged', 3000],
      ['First fill to last sell', 27_000], ['Last sell to latest receipt', 2000],
    ])
    expect(spansOf(bought.slice(0, 2)).map((s) => s.label)).toEqual(['Entry order to acknowledged'])
  })
})

describe('a trade the owner took over', () => {
  const taken = [
    ...bought,
    event(10, 'AllocationChanged', null, [word('policy', 'USER_MANAGED'), { name: 'open_qty', value: { kind: 'QTY', value: '1' } }]),
    event(11, 'OrderCancelled', 'p'),
  ]
  const open = { ...trade, closed: null, exit_reason: null }

  it('says on the protection card that the sell was cancelled and who manages', () => {
    expect(card(cards(taken, open), 'PROTECT')).toMatchObject({ tone: 'warn', callouts: ['The protective sell was cancelled. You manage this trade now.'] })
    expect(card(cards(taken.slice(0, -1), open), 'PROTECT')?.callouts).toEqual(['You manage this trade now.'])
    expect(card(cards(bought, open), 'PROTECT')?.callouts).toEqual([])
  })

  it('shows the change among the key steps, once', () => {
    expect(ownerManages(taken)).toBe(true)
    expect(ownerManages(bought)).toBe(false)
    expect(managementChanges(taken).size).toBe(1)
    const changed = stepsOf(taken, null, 'USD').filter((s) => s.title === 'Management changed')
    expect(changed.map((s) => [s.bookkeeping, s.tone])).toEqual([[false, 'warn']])
  })
})
