import { describe, expect, it } from 'vitest'
import type { Mode, StageLatency } from '@/contract/types'
import { bookOf, itemName, readingText, stageText } from './words'
const mode = (automated_book: Mode['automated_book']): Mode => ({
  environment: 'paper', dry_run: { paper: automated_book === 'DRY', live: true }, manual_route: { paper: 'SIM', live: 'SIM' }, kill_switch: false, automated_book,
})
describe('the words of the Dashboard', () => {
  it('shows the book that automated entries go to', () => {
    expect(bookOf(mode('DRY'))).toBe('dry_run')
    expect(bookOf(mode('PAPER'))).toBe('real')
    expect(bookOf(mode('LIVE'))).toBe('real')
  })
  it('names each light of the readiness strip by what it stands for', () => {
    expect(itemName({ item: 'ENGINE', missing: null })).toBe('Engine')
    expect(itemName({ item: 'VENUE', id: 'ibkr', missing: null })).toBe('Broker IBKR')
    expect(itemName({ item: 'FEED', id: 'SPX', missing: null })).toBe('SPX feed')
    expect(itemName({ item: 'OPTION_HISTORY', id: 'QQQ', missing: null })).toBe('QQQ option history')
  })
  it('says a reading that nothing measured, and gives no value for it', () => {
    expect(readingText({ level: 'NOT_MEASURED' })).toBe('Not measured')
    expect(readingText({ level: 'WARNING', value: '12' })).toBe('Warning: 12')
  })
  it('names the stage and, where it has one, the broker', () => {
    const stage = (venue: StageLatency['venue']): StageLatency => ({ stage: 'venue_ack', venue, samples: 1, took: { p50_us: 1, p95_us: 1, p99_us: 1, p999_us: 1 }, queued: null })
    expect(stageText(stage(null))).toBe('Broker acknowledged')
    expect(stageText(stage('sim'))).toBe('Broker acknowledged · Simulator')
  })
})
