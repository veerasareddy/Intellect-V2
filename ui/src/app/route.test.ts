import { describe, expect, it } from 'vitest'
import { DEFAULT_PAGE, PAGES, hashFor, parseHash } from './route'

describe('parseHash', () => {
  it('opens every page by its own key', () => {
    for (const { key } of PAGES) expect(parseHash(hashFor(key)).page).toBe(key)
  })

  it('falls back to the dashboard for an empty or unknown hash', () => {
    expect(parseHash('').page).toBe(DEFAULT_PAGE)
    expect(parseHash('#nonsense').page).toBe(DEFAULT_PAGE)
  })

  it('keeps the query string', () => {
    const route = parseHash('#trade-center?tab=story&trade=T-42')
    expect(route.page).toBe('trade-center')
    expect(route.params.get('tab')).toBe('story')
    expect(route.params.get('trade')).toBe('T-42')
  })

  it('sends the old Health hash to the Dashboard', () => {
    expect(parseHash('#health').page).toBe('dashboard')
  })

  it.each([
    ['#watchdog', 'active'],
    ['#timeline', 'story'],
    ['#rejected', 'decisions'],
    ['#snipers', 'decisions'],
  ])('redirects %s to a Trade Story tab', (hash, tab) => {
    const route = parseHash(hash)
    expect(route.page).toBe('trade-center')
    expect(route.params.get('tab')).toBe(tab)
  })
})
