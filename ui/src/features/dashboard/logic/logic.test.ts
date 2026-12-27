import { describe, expect, it } from 'vitest'
import type { HealthSnapshot } from '@/data/health'
import { downsample } from './downsample'
import { feedStatus } from './feedStatus'
import { formatAge, formatClock, formatDate, formatMinute, formatPrice, formatUptime } from './format'
import { cpuTone, latencyTone, memoryPercent, slotPercent, slotTone } from './gauges'
import { priceAge } from './priceAge'
import { stabilise, HOLD_MS } from './stability'
import { expiryLabel, flowWaitingReason, summariseFlow } from './flowSummary'

const NOW = Date.parse('2026-11-16T15:00:30Z')
const clock = (iso: string) => iso.slice(11, 19)

function snapshot(overrides: { running?: boolean; shutdown?: boolean; timestamp?: string; meta?: Record<string, { source: string; age_sec: number | null }> } = {}): HealthSnapshot {
  return {
    status: 'live', timestamp: overrides.timestamp ?? '2026-11-16T15:00:29Z', seq: 7,
    data: {
      system: { running: overrides.running ?? true, shutdown: overrides.shutdown ?? false, pid: 1, broker_connected: true, environment: 'paper', dry_run: false },
      prices: {}, symbols: {}, instrument: { primary_trade: 'SPX' }, mdm: { total: 1, limit: 95, by_owner: {} },
      es_gate: { open: true, label: 'OPEN' }, candles: [], es_2m_closes: [], es_2m_timestamps: [], greek_streaming: {}, strategy_scanners: [],
      ...(overrides.meta ? { prices_meta: overrides.meta } : {}),
    },
  }
}

describe('feedStatus', () => {
  it('is offline with no snapshot, a stopped system, or a payload older than a minute', () => {
    expect(feedStatus(null, NOW, clock).tone).toBe('offline')
    expect(feedStatus(snapshot({ running: false }), NOW, clock).tone).toBe('offline')
    expect(feedStatus(snapshot({ shutdown: true }), NOW, clock).tone).toBe('offline')
    expect(feedStatus(snapshot({ timestamp: '2026-11-16T14:58:00Z' }), NOW, clock).tone).toBe('offline')
  })

  it('is live when any symbol ticked within 30 seconds, whatever the payload age', () => {
    const status = feedStatus(snapshot({ timestamp: '2026-11-16T15:00:20Z', meta: { ES: { source: 'tick', age_sec: 0.4 }, IWM: { source: 'tick', age_sec: 40 } } }), NOW, clock)
    expect(status).toMatchObject({ tone: 'live', text: '1/2 symbols ticking · freshest <1s' })
  })

  it('is stale when every tick is older than 30 seconds, and names the freshest', () => {
    const status = feedStatus(snapshot({ meta: { ES: { source: 'tick', age_sec: 45 }, SPX: { source: 'tick', age_sec: 31 } } }), NOW, clock)
    expect(status).toMatchObject({ tone: 'stale', label: 'STALE', text: 'last tick 31s ago (SPX)' })
  })

  it('does not count derived values as a feed', () => {
    const status = feedStatus(snapshot({ meta: { ES: { source: 'chain_atm', age_sec: 0 }, SPX: { source: 'bar_close', age_sec: 0 } } }), NOW, clock)
    expect(status).toMatchObject({ tone: 'offline', label: 'NO DATA' })
  })

  it('falls back to payload age when the backend sends no provenance', () => {
    expect(feedStatus(snapshot(), NOW, clock)).toMatchObject({ tone: 'live', text: '15:00:29 · seq 7' })
    expect(feedStatus(snapshot({ timestamp: '2026-11-16T14:59:40Z' }), NOW, clock).tone).toBe('stale')
  })
})

describe('priceAge', () => {
  it('says there is no feed when the source is missing or none', () => {
    expect(priceAge(undefined).text).toBe('no feed')
    expect(priceAge({ source: 'none' }).text).toBe('no feed')
  })

  it('labels derived values instead of showing them as live', () => {
    expect(priceAge({ source: 'chain_atm' })).toMatchObject({ text: 'chain', tone: 'warn' })
    expect(priceAge({ source: 'bar_close' }).text).toBe('bar close')
  })

  it('tones a live tick by what the age means for trading', () => {
    expect(priceAge({ source: 'tick', age_sec: 0.3 })).toMatchObject({ text: '<1s', tone: 'good' })
    expect(priceAge({ source: 'tick', age_sec: 12 })).toMatchObject({ text: '12s', tone: 'ok' })
    expect(priceAge({ source: 'tick', age_sec: 90 })).toMatchObject({ text: '2m', tone: 'warn' })
    expect(priceAge({ source: 'tick', age_sec: null }).text).toBe('—')
  })
})

describe('gauges', () => {
  it('maps thresholds to tones', () => {
    expect(cpuTone(36)).toBe('good')
    expect(cpuTone(60)).toBe('warn')
    expect(cpuTone(81)).toBe('bad')
    expect(latencyTone(100)).toBe('muted')
    expect(latencyTone(600)).toBe('warn')
    expect(latencyTone(2500)).toBe('bad')
  })

  it('treats 91 of 95 slots as a warning and 94 as critical', () => {
    expect(slotTone(90, 95)).toBe('good')
    expect(slotTone(91, 95)).toBe('warn')
    expect(slotTone(94, 95)).toBe('bad')
    expect(slotTone(500, 999)).toBe('good')
  })

  it('computes percentages', () => {
    expect(slotPercent(89, 95)).toBe(94)
    expect(slotPercent(40, 999)).toBe(20)
    expect(slotPercent(100, 999)).toBe(30)
    expect(memoryPercent(1166, 2000)).toBe(58)
    expect(memoryPercent(5000, 2000)).toBe(100)
  })
})

describe('formatting', () => {
  it('shows missing values as a dash, never zero', () => {
    expect(formatPrice(null)).toBe('—')
    expect(formatPrice(undefined)).toBe('—')
    expect(formatPrice(5952.08)).toBe('5,952.08')
    expect(formatPrice(0)).toBe('0.00')
  })

  it('formats ages and uptime', () => {
    expect(formatAge(null)).toBe('')
    expect(formatAge(5)).toBe('5s')
    expect(formatAge(300)).toBe('5m')
    expect(formatAge(7200)).toBe('2h')
    expect(formatUptime(45)).toBe('45s')
    expect(formatUptime(1500)).toBe('25m')
    expect(formatUptime(3 * 3600 + 120)).toBe('3h 2m')
    expect(formatUptime(2 * 3600)).toBe('2h')
  })
})

describe('stabilise', () => {
  it('rises at once and falls only after holding lower for five seconds', () => {
    const a = stabilise(null, 89, 0)
    const up = stabilise(a, 92, 1000)
    expect(up.value).toBe(92)
    expect(stabilise(up, 88, 1000 + HOLD_MS).value).toBe(92)
    expect(stabilise(up, 88, 1000 + HOLD_MS + 1).value).toBe(88)
  })
})

describe('downsample', () => {
  const series = { values: Array.from({ length: 400 }, (_, i) => Math.sin(i / 10) * 100), labels: Array.from({ length: 400 }, (_, i) => String(i)) }

  it('returns short series unchanged', () => {
    const short = { values: [1, 2, 3], labels: ['a', 'b', 'c'] }
    expect(downsample(short, 120)).toBe(short)
  })

  it('keeps the first and last points and the requested count', () => {
    const out = downsample(series, 120)
    expect(out.values).toHaveLength(120)
    expect(out.labels).toHaveLength(120)
    expect(out.values[0]).toBe(series.values[0])
    expect(out.values[119]).toBe(series.values[399])
  })

  it('keeps the extremes of the shape', () => {
    const out = downsample(series, 120)
    expect(Math.max(...out.values)).toBeGreaterThan(95)
    expect(Math.min(...out.values)).toBeLessThan(-95)
  })
})

describe('flow summary', () => {
  const flow = { call_premium: 1_200_000, put_premium: 900_000, net_premium: 300_000 }

  it('calls a ratio above 1.1 bullish and below 0.9 bearish', () => {
    expect(summariseFlow({ ...flow, cp_ratio: 1.33 }).bias).toBe('BULLISH')
    expect(summariseFlow({ ...flow, cp_ratio: 0.8 }).bias).toBe('BEARISH')
    expect(summariseFlow({ ...flow, cp_ratio: 1.0 }).bias).toBe('NEUTRAL')
  })

  it('derives the ratio from premiums when the server sends none', () => {
    expect(summariseFlow(flow).ratio).toBeCloseTo(1.333, 2)
    expect(summariseFlow({ ...flow, put_premium: 0 }).ratio).toBeNull()
    expect(summariseFlow(null)).toEqual({ net: null, ratio: null, bias: 'NEUTRAL' })
  })

  it('explains why there is no chart yet', () => {
    const warming = { status: 'warming', data: { ...flow, contracts_expected: 82, contracts_live: 0 } }
    expect(flowWaitingReason(warming, 'SPX', 5950)).toBe('Waiting for SPX option quotes (ATM 5950)')
    expect(flowWaitingReason({ ...warming, data: { ...flow, contracts_expected: 82, contracts_live: 40 } }, 'SPX', null)).toBe('40/82 contracts live')
    expect(flowWaitingReason(null, 'SPX', null)).toBe('Waiting for flow data...')
  })

  it('formats the expiry as month/day', () => {
    expect(expiryLabel('20261112')).toBe('11/12')
    expect(expiryLabel(null)).toBe('')
  })
})

describe('every time in ET (REQ-UI-047)', () => {
  it('writes the clock, the minute and the day of New York whatever the computer’s zone', () => {
    expect(formatClock('2026-07-01T03:59:58Z')).toBe('23:59:58 ET')
    expect(formatMinute('2026-07-01T03:59:58Z')).toBe('23:59 ET')
    expect(formatDate('2026-07-01T03:59:58Z')).toBe('2026-06-30')
    expect([formatClock(null), formatMinute('no'), formatDate(undefined)]).toEqual(['—', '', ''])
  })
})
