import { describe, expect, it } from 'vitest'
import { chain } from '../testData'
import { neighbourStrike, pickByDelta } from './chain'

describe('pickByDelta', () => {
  it('picks the strike whose delta is closest, by size for a put', () => {
    expect(pickByDelta(chain(), 'C', 0.3)).toBe(6005)
    expect(pickByDelta(chain(), 'C', 0.5)).toBe(6000)
    expect(pickByDelta(chain(), 'P', 0.5)).toBe(6000)
  })
  it('passes over a contract without a two-sided quote or a delta', () => {
    expect(pickByDelta(chain({ bid: null }), 'C', 0.3)).toBe(6000)
    expect(pickByDelta(chain({ delta: null }), 'C', 0.3)).toBe(6000)
    expect(pickByDelta(null, 'C', 0.3)).toBeNull()
  })
})

describe('neighbourStrike', () => {
  it('moves one row and stays inside the chain', () => {
    expect([neighbourStrike(chain(), 6000, 1), neighbourStrike(chain(), 6005, 1), neighbourStrike(chain(), 6000, -1)]).toEqual([6005, 6005, 6000])
  })
  it('starts at the strike at the money when none is chosen', () => {
    expect(neighbourStrike(chain(), null, 1)).toBe(6000)
    expect(neighbourStrike(null, null, 1)).toBeNull()
  })
})
