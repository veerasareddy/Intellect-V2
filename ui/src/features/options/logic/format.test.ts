import { describe, expect, it } from 'vitest'
import { favoursChip, leanChip, placed, reasonsOf, regimeChip, valueOf } from './format'

describe('the words of the Options page', () => {
  it('says what a card leans, and keeps price and gamma out of the direction words', () => {
    expect(leanChip('BULL')).toEqual({ text: '\u2197 BULL', tone: 'good' })
    expect(leanChip('NEUTRAL').tone).toBe('muted')
    expect(favoursChip('BUYERS').text).toBe('\u2197 FAVORS BUYERS')
    expect(favoursChip('SELLERS').text).toBe('\u2198 FAVORS SELLERS')
    expect(favoursChip('FAIR').text).toBe('\u2192 FAIR PRICE')
    expect(regimeChip('SHORT').text).toBe('\u26a1 TRENDING')
    expect(regimeChip('LONG').text).toBe('\u25ce PINNED')
  })
})

describe('a figure that is missing', () => {
  it('has no value', () => {
    expect(valueOf({ value: '0' })).toBe('0')
    expect(valueOf({ unknown: 'no open interest' })).toBeNull()
  })
  it('gives each reason once, with every figure that it explains', () => {
    const none = { unknown: 'nothing is watched' }
    expect(reasonsOf([['Call IV', none], ['Spread', { value: '1' }], ['Put IV', none], ['IV rank', { unknown: 'it needs 252 sessions' }]])).toEqual([
      { labels: 'Call IV, Put IV', reason: 'Nothing is watched.' },
      { labels: 'IV rank', reason: 'It needs 252 sessions.' },
    ])
  })
})

describe('the marker on a range', () => {
  it('stands where the value is between the ends, and nowhere when it is outside', () => {
    expect(placed('100', '100', '200')).toBe(0)
    expect(placed('150', '100', '200')).toBe(50)
    expect(placed('200', '100', '200')).toBe(100)
    expect(placed('99.99', '100', '200')).toBeNull()
    expect(placed('200.01', '100', '200')).toBeNull()
  })
})
