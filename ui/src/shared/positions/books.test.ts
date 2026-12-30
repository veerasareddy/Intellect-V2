import { describe, expect, it } from 'vitest'
import { books } from './books'
import { NOTHING, totals } from './testData'

describe('books', () => {
  const t = totals()
  const named = (real: typeof t, dry_run: typeof t) => books({ real, dry_run }).map((b) => b.label)

  it('are never added: a dry run has its own row beside the broker’s', () => {
    expect(named(t, t)).toEqual(['At the broker', 'Dry run'])
    expect(named(NOTHING, t)).toEqual(['Dry run'])
    expect(named(t, NOTHING)).toEqual([null])
    expect(named(NOTHING, NOTHING)).toEqual([null])
    expect(named(totals({ positions: 0 }), t)).toEqual(['At the broker', 'Dry run'])
  })
})
