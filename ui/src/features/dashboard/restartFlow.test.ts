import { describe, expect, it } from 'vitest'
import type { HealthSnapshot } from '@/data/health'
import { pollUntilBack, type PollDeps } from './restartFlow'

function snap(live: boolean): HealthSnapshot {
  return {
    status: live ? 'live' : 'degraded', timestamp: '2026-11-16T15:00:00Z', seq: 1,
    data: {
      system: { running: true, shutdown: false, pid: 1, broker_connected: live, environment: 'paper', dry_run: false },
      prices: live ? { SPX: 5950 } : {}, symbols: {}, instrument: { primary_trade: 'SPX' }, mdm: { total: 0, limit: 95, by_owner: {} },
      es_gate: { open: true, label: 'OPEN' }, candles: [], es_2m_closes: [], es_2m_timestamps: [], greek_streaming: {}, strategy_scanners: [],
    },
  }
}

function fakes(replies: (HealthSnapshot | null)[]) {
  const notices: string[] = []
  const slept: number[] = []
  let i = 0
  const deps: PollDeps = {
    snapshot: () => Promise.resolve(replies[i++] ?? null),
    sleep: (ms) => { slept.push(ms); return Promise.resolve() },
    notice: (m) => notices.push(m),
    cancelled: () => false,
  }
  return { deps, notices, slept }
}

describe('pollUntilBack', () => {
  it('returns the snapshot as soon as the system is live and priced', async () => {
    const { deps, notices } = fakes([null, snap(false), snap(true)])
    const result = await pollUntilBack(deps, 10)
    expect(result?.status).toBe('live')
    expect(notices).toEqual(['⏳ Waiting for backend… (2s)', '⏳ Warming up (4s) — … IBKR  … Prices  … Chains'])
  })

  it('gives up with null after the allowed attempts, sleeping between each', async () => {
    const { deps, slept } = fakes([])
    expect(await pollUntilBack(deps, 3)).toBeNull()
    expect(slept).toEqual([2000, 2000, 2000])
  })

  it('counts elapsed time from the head start', async () => {
    const { deps, notices } = fakes([null])
    await pollUntilBack(deps, 1, 4)
    expect(notices[0]).toBe('⏳ Waiting for backend… (6s)')
  })

  it('stops quietly when cancelled', async () => {
    const { deps } = fakes([snap(true)])
    expect(await pollUntilBack({ ...deps, cancelled: () => true }, 5)).toBeNull()
  })
})
