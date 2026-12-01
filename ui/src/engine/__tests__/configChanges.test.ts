import { describe, expect, it } from 'vitest'
import { ConfigAuthority } from '../config'
import { optionsOf, readOnlyWhy } from '../configRules'
const PLANS = ['WM235K', 'WM100K']
const fresh = (): ConfigAuthority => new ConfigAuthority(0)
describe('checking a configuration change (REQ-CFG-003)', () => {
  it('accepts values inside their limits and refuses those outside, naming the limit', () => {
    const c = fresh()
    expect(c.check({ 'risk.max_open_positions': 8, 'risk.fat_finger_pct': 0.15 }, PLANS)).toEqual({})
    expect(c.check({ 'risk.max_open_positions': 0 }, PLANS)['risk.max_open_positions']).toBe('BELOW_MIN 1')
    expect(c.check({ 'risk.max_open_positions': 101 }, PLANS)['risk.max_open_positions']).toBe('ABOVE_MAX 100')
    expect(c.check({ 'risk.max_open_positions': 2.5 }, PLANS)['risk.max_open_positions']).toBe('NOT_AN_INTEGER')
    expect(c.check({ 'risk.max_open_positions': 'abc' }, PLANS)['risk.max_open_positions']).toBe('NOT_A_NUMBER')
  })
  it('reads a number typed as text, since the screen sends what was typed', () => {
    expect(fresh().check({ 'risk.max_open_positions': '8' }, PLANS)).toEqual({})
  })
  it('refuses an unknown setting, a wrong kind of value, and a choice that is not offered', () => {
    const c = fresh()
    expect(c.check({ 'no.such.setting': 1 }, PLANS)['no.such.setting']).toBe('UNKNOWN_FIELD')
    expect(c.check({ 'manual.quick_mode': 'yes' }, PLANS)['manual.quick_mode']).toBe('NOT_YES_OR_NO')
    expect(c.check({ 'spread.price_mode': 'sideways' }, PLANS)['spread.price_mode']).toBe('NOT_AN_OPTION')
    expect(c.check({ 'spread.price_mode': 'natural' }, PLANS)).toEqual({})
    expect(c.check({ 'wealth.active_plan': 'WM999K' }, PLANS)['wealth.active_plan']).toBe('NOT_AN_OPTION')
    expect(c.check({ 'wealth.active_plan': 'WM100K' }, PLANS)).toEqual({})
  })
  it('checks names, clock times and time zones', () => {
    const c = fresh()
    expect(c.check({ 'owner.display_name': '' }, PLANS)['owner.display_name']).toBe('NAME_LENGTH')
    expect(c.check({ 'owner.display_name': 'x'.repeat(41) }, PLANS)['owner.display_name']).toBe('NAME_LENGTH')
    expect(c.check({ 'owner.display_name': 'Veera' }, PLANS)).toEqual({})
    expect(c.check({ 'owner.timezone': 'Mars/Olympus' }, PLANS)['owner.timezone']).toBe('NOT_A_TIME_ZONE')
    expect(c.check({ 'owner.timezone': 'America/Chicago' }, PLANS)).toEqual({})
    expect(c.check({ 'backups.daily_time_et': '25:00' }, PLANS)['backups.daily_time_et']).toBe('NOT_A_CLOCK_TIME')
    expect(c.check({ 'backups.daily_time_et': '17:45' }, PLANS)).toEqual({})
  })
  it('refuses settings that are not edited here, and says which kind they are', () => {
    const c = fresh()
    expect(c.check({ 'mode.dry_run.live': false }, PLANS)['mode.dry_run.live']).toBe('READ_ONLY')
    expect(c.check({ 'mode.environment': 'live' }, PLANS)['mode.environment']).toBe('READ_ONLY')
    expect(c.check({ 'instrument.SPX.multiplier': 50 }, PLANS)['instrument.SPX.multiplier']).toBe('READ_ONLY')
    expect(c.check({ 'alerts.quiet_hours': 'off' }, PLANS)['alerts.quiet_hours']).toBe('READ_ONLY')
  })
  it('refuses a feed-down time that is not longer than the feed-stale time', () => {
    const c = fresh()
    expect(c.check({ 'market.feed_stale_s': 30, 'market.feed_down_s': 20 }, PLANS)['market.feed_down_s']).toContain('MUST_EXCEED')
    expect(c.check({ 'market.feed_stale_s': 10, 'market.feed_down_s': 20 }, PLANS)).toEqual({})
    expect(c.check({ 'market.feed_stale_s': 60 }, PLANS)['market.feed_down_s']).toContain('MUST_EXCEED')
  })
})
describe('applying changes as one version', () => {
  it('stores every change in one new version, with numbers stored as numbers', () => {
    const c = fresh()
    const before = c.version
    const r = c.applyChanges({ 'risk.max_open_positions': '8', 'spread.price_mode': 'natural' }, 1000, 'tidy up', PLANS)
    expect(r).toMatchObject({ ok: true, version: before + 1 })
    expect(c.version).toBe(before + 1)
    expect(c.effective.values['risk.max_open_positions']).toBe(8)
    expect(c.effective.values['spread.price_mode']).toBe('natural')
    expect(c.history().at(-1)).toMatchObject({ version: before + 1, changes: 2, note: 'tidy up' })
    expect(c.history().at(-1)?.changed.sort()).toEqual(['risk.max_open_positions', 'spread.price_mode'])
  })
  it('stores nothing when any one change is refused, and names the refused one', () => {
    const c = fresh()
    const before = c.version
    const r = c.applyChanges({ 'risk.max_open_positions': 8, 'risk.fat_finger_pct': 5 }, 1000, '', PLANS)
    expect(r.ok).toBe(false)
    expect(r.ok ? {} : r.errors).toEqual({ 'risk.fat_finger_pct': 'ABOVE_MAX 1' })
    expect(c.version).toBe(before)
    expect(c.effective.values['risk.max_open_positions']).toBe(5)
  })
  it('does not make a version out of a change that changes nothing', () => {
    const c = fresh()
    const r = c.applyChanges({ 'risk.max_open_positions': 5, 'manual.quick_mode': false }, 1000, '', PLANS)
    expect(r).toEqual({ ok: false, errors: { _: 'NO_CHANGE' } })
    expect(c.history()).toHaveLength(1)
  })
  it('puts an earlier version back as a new version and leaves the earlier one as it was', () => {
    const c = fresh()
    c.applyChanges({ 'risk.max_open_positions': 8 }, 1000, 'eight', PLANS)
    const v = c.version
    expect(c.rollback(41, 2000)).toEqual({ ok: true, version: v + 1 })
    expect(c.effective.values['risk.max_open_positions']).toBe(5)
    expect(c.versionValues(v)?.['risk.max_open_positions']).toBe(8)
    expect(c.history().at(-1)?.changed).toEqual(['risk.max_open_positions'])
  })
})
describe('what the rules say about a setting', () => {
  it('lists the choices of an enumerated setting and knows which settings are not edited here', () => {
    expect(optionsOf('spread.price_mode')).toEqual(['natural', 'mid', 'aggressive'])
    expect(optionsOf('risk.max_open_positions')).toBeNull()
    expect(readOnlyWhy({ template: 'mode.environment', type: 'enum' } as never)).toBe('DASHBOARD')
    expect(readOnlyWhy({ template: 'instrument.{instrument}.tick_grid', type: 'list' } as never)).toBe('REGISTRY')
    expect(readOnlyWhy({ template: 'alerts.sms.opt_in_state', type: 'enum' } as never)).toBe('CONSENT')
    expect(readOnlyWhy({ template: 'alerts.quiet_hours', type: 'schedule' } as never)).toBe('STRUCTURED')
    expect(readOnlyWhy({ template: 'risk.max_open_positions', type: 'int' } as never)).toBeNull()
  })
})
