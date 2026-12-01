import { describe, expect, it } from 'vitest'
import type { Check } from '@/data/studio'
import type { Preview } from '@/data/studioPublish'
import { applyHint } from './usePublish'
const check = (over: Partial<Check> = {}): Check => ({ valid: true, issues: [], conditions: 1, depth: 1, needs: [], looks_at_strike: false, reads_as: '', draft_hash: 'h1', ...over })
const preview = (hash: string): Preview => ({ engine: 'REPLAY', label: '', kind: 'SCANNER', draft_hash: hash, sessions: 5, from: '', to: '', counts: [], samples: [], samples_total: 0, skipped: [], conditions: [], notes: [] })
describe('why Apply is not available', () => {
  it('waits while the draft is being saved, and says when it could not be saved', () => {
    expect(applyHint({ check: check(), state: 'saving', edited: true, preview: preview('h1') })).toBe('Saving your changes…')
    expect(applyHint({ check: check(), state: 'failed', edited: true, preview: preview('h1') })).toBe('Your changes could not be saved.')
  })
  it('has nothing to apply without changes, and nothing to apply that does not check out', () => {
    expect(applyHint({ check: check(), state: 'saved', edited: false, preview: preview('h1') })).toBe('No changes to apply.')
    expect(applyHint({ check: check({ valid: false }), state: 'saved', edited: true, preview: null })).toBe('Fix what the check lists first.')
    expect(applyHint({ check: null, state: 'saved', edited: true, preview: null })).toBe('Fix what the check lists first.')
  })
  it('needs a preview of exactly this draft, and nothing is in the way once there is one', () => {
    expect(applyHint({ check: check(), state: 'saved', edited: true, preview: null })).toContain('Preview this draft first.')
    expect(applyHint({ check: check(), state: 'saved', edited: true, preview: preview('older') })).toContain('Preview this draft first.')
    expect(applyHint({ check: check(), state: 'saved', edited: true, preview: preview('h1') })).toBeNull()
  })
})
