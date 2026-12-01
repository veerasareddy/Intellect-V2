import { describe, expect, it } from 'vitest'
import type { HealthSnapshot } from '@/data/health'
import type { Positions } from '@/data/positions'
import type { FeedStatus } from './feedStatus'
import type { ReadyItem } from './readiness'
import { connectedBrokers, healthTiles } from './tiles'
const system = { running: true, shutdown: false, broker_connected: true, tastytrade_connected: true, dxfeed_connected: true } as unknown as HealthSnapshot['data']['system']
const snap = (over: Record<string, unknown> = {}) => ({ data: { system: { ...system, ...over } } }) as unknown as Pick<HealthSnapshot, 'data'>
const feedOf = (tone: FeedStatus['tone'], ageSec: number | null): FeedStatus => ({ tone, label: tone.toUpperCase(), text: tone, ageSec })
const live = feedOf('live', 1.4)
const bars: ReadyItem = { label: 'SPX Bars', tone: 'ready', text: 'Ready', title: '58/58 strikes ready' }
const positions = (summary: Record<string, number>) => ({ summary }) as unknown as Positions
const by = (tiles: ReturnType<typeof healthTiles>, key: string) => tiles.find((t) => t.key === key)
describe('the five health tiles', () => {
  it('come in the order engine, market data, brokers, option history, protection', () => {
    expect(healthTiles(snap(), live, [bars], positions({ positions: 0, covered: 0 })).map((t) => t.key)).toEqual(['engine', 'market', 'brokers', 'history', 'protection'])
  })
  it('say the engine is running or stopped, and how old the last word from it is', () => {
    expect(by(healthTiles(snap(), live, [], null), 'engine')).toMatchObject({ value: 'Running', note: 'last word 1s ago', tone: 'ok', to: null })
    expect(by(healthTiles(snap({ running: false }), live, [], null), 'engine')).toMatchObject({ value: 'Stopped', tone: 'bad' })
    expect(by(healthTiles(snap({ shutdown: true }), live, [], null), 'engine')?.tone).toBe('bad')
  })
  it('grade the market data by the feed: live, stale or offline', () => {
    expect(by(healthTiles(snap(), live, [], null), 'market')).toMatchObject({ value: 'Live', tone: 'ok', note: 'updated 1s ago' })
    expect(by(healthTiles(snap(), feedOf('stale', 20), [], null), 'market')).toMatchObject({ value: 'Stale', tone: 'warn' })
    expect(by(healthTiles(snap(), feedOf('offline', null), [], null), 'market')).toMatchObject({ value: 'Offline', tone: 'bad', note: 'age not known' })
  })
  it('count the brokers that are connected by name, name the data feed apart, and say orders cannot be sent when none is', () => {
    expect(by(healthTiles(snap(), live, [], null), 'brokers')).toMatchObject({ value: '2 connected', note: 'IBKR, Tastytrade · data: DXFeed', tone: 'ok', to: { page: 'config', section: 'connections' } })
    expect(by(healthTiles(snap({ broker_connected: false, tastytrade_connected: false, dxfeed_connected: false }), live, [], null), 'brokers')).toMatchObject({ value: 'None connected', note: 'orders cannot be sent', tone: 'bad' })
    expect(connectedBrokers(system)).toEqual(['IBKR', 'Tastytrade'])
  })
  it('show the option history readiness the way the feeds strip does, and say when it has not been read', () => {
    expect(by(healthTiles(snap(), live, [bars], null), 'history')).toMatchObject({ value: 'Ready', note: '58/58 strikes ready', tone: 'ok', to: { page: 'options-intelligence' } })
    expect(by(healthTiles(snap(), live, [{ ...bars, title: '58/58 strikes ready; 24 listed late or unavailable, left out and named on the Options page' }], null), 'history')?.note).toBe('58/58 strikes ready · 24 left out')
    expect(by(healthTiles(snap(), live, [{ label: 'ES Bars', tone: 'loading', text: '71% (~12m)' }], null), 'history')).toMatchObject({ value: '71% (~12m)', tone: 'warn', note: 'ES Bars' })
    expect(by(healthTiles(snap(), live, [], null), 'history')).toMatchObject({ value: 'Not read yet', tone: 'muted' })
  })
  it('say how many open positions are protected, and are red when one is not', () => {
    expect(by(healthTiles(snap(), live, [], positions({ positions: 3, covered: 3 })), 'protection')).toMatchObject({ value: '3 of 3', tone: 'ok', note: 'every open position is protected' })
    expect(by(healthTiles(snap(), live, [], positions({ positions: 3, covered: 2 })), 'protection')).toMatchObject({ value: '2 of 3', tone: 'bad', note: 'a position has no protective order' })
    expect(by(healthTiles(snap(), live, [], positions({ positions: 0, covered: 0 })), 'protection')).toMatchObject({ value: 'Nothing open', tone: 'muted' })
    expect(by(healthTiles(snap(), live, [], null), 'protection')).toMatchObject({ value: '—', tone: 'muted' })
  })
})
