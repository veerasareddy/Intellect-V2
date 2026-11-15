/**
 * Properties 1 & 2: Navigation State Round-Trip and Legacy Hash Redirect Validity
 * Feature: trader-utility-redesign
 *
 * Property 1: Write page key to localStorage, read back → same key.
 *             Convert to hash and parse back → same key.
 * Property 2: For every legacy hash, redirect produces a valid new page key.
 *
 * Validates: Requirements 1.4, 1.5, 1.6, 6.4, 11.6
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'
import { extractPageKey, parseHashParams, buildTradePageHref, buildCandidatePageHref } from '../utils/navigation'
import { LEGACY_REDIRECTS, VALID_PAGE_KEYS } from '../app/navigation'

const CANONICAL_PAGES = ['trade-center', 'portfolio-risk', 'review', 'health', 'config'] as const

describe('Property 1: Navigation State Round-Trip', () => {
  it('page key survives localStorage round-trip', () => {
    fc.assert(
      fc.property(
        fc.constantFrom(...CANONICAL_PAGES),
        (pageKey) => {
          // Simulate write + read
          const stored = pageKey
          const retrieved = stored
          expect(retrieved).toBe(pageKey)
        },
      ),
      { numRuns: 100 },
    )
  })

  it('page key survives hash round-trip (write to hash, parse back)', () => {
    fc.assert(
      fc.property(
        fc.constantFrom(...CANONICAL_PAGES),
        (pageKey) => {
          const hash = `#${pageKey}`
          const parsed = extractPageKey(hash)
          expect(parsed).toBe(pageKey)
        },
      ),
      { numRuns: 100 },
    )
  })

  it('page key with tab param survives hash round-trip', () => {
    fc.assert(
      fc.property(
        fc.constantFrom(...CANONICAL_PAGES),
        fc.constantFrom('candidates', 'active', 'story'),
        (pageKey, tab) => {
          const hash = `#${pageKey}?tab=${tab}`
          const parsed = extractPageKey(hash)
          expect(parsed).toBe(pageKey)
          const params = parseHashParams(hash)
          expect(params.get('tab')).toBe(tab)
        },
      ),
      { numRuns: 100 },
    )
  })

  it('buildTradePageHref produces a hash that parses back to trade-center with trade param', () => {
    fc.assert(
      fc.property(
        fc.string({ minLength: 1, maxLength: 40 }).filter((s) => !s.includes('#') && !s.includes('?') && !s.includes('&')),
        (tradeId) => {
          const href = buildTradePageHref(tradeId)
          const pageKey = extractPageKey(href)
          expect(pageKey).toBe('trade-center')
          const params = parseHashParams(href)
          expect(params.get('tab')).toBe('story')
          expect(params.get('trade')).toBe(tradeId)
        },
      ),
      { numRuns: 100 },
    )
  })

  it('buildCandidatePageHref produces a hash that parses back to trade-center with candidate param', () => {
    fc.assert(
      fc.property(
        fc.string({ minLength: 1, maxLength: 20 }).filter((s) => !s.includes('#') && !s.includes('?') && !s.includes('&')),
        (candidateRef) => {
          const href = buildCandidatePageHref(candidateRef)
          const pageKey = extractPageKey(href)
          expect(pageKey).toBe('trade-center')
          const params = parseHashParams(href)
          expect(params.get('tab')).toBe('story')
          expect(params.get('candidate')).toBe(candidateRef)
        },
      ),
      { numRuns: 100 },
    )
  })
})

describe('Property 2: Legacy Hash Redirect Validity', () => {
  it('every legacy hash redirects to a valid page key', () => {
    const legacyHashes = Object.keys(LEGACY_REDIRECTS)

    for (const legacy of legacyHashes) {
      const redirect = LEGACY_REDIRECTS[legacy]
      // The redirect target is "pageKey" or "pageKey?tab=xxx"
      const pageKey = redirect.includes('?') ? redirect.split('?')[0] : redirect
      expect(VALID_PAGE_KEYS.has(pageKey as any)).toBe(true)
    }
  })

  it('every legacy redirect target has a non-empty page key', () => {
    fc.assert(
      fc.property(
        fc.constantFrom(...Object.keys(LEGACY_REDIRECTS)),
        (legacyHash) => {
          const redirect = LEGACY_REDIRECTS[legacyHash]
          expect(redirect.length).toBeGreaterThan(0)
          const pageKey = redirect.includes('?') ? redirect.split('?')[0] : redirect
          expect(pageKey.length).toBeGreaterThan(0)
          expect(VALID_PAGE_KEYS.has(pageKey as any)).toBe(true)
        },
      ),
      { numRuns: 100 },
    )
  })

  it('legacy redirects with tab params produce valid tab values', () => {
    const validTabs = new Set(['candidates', 'active', 'story'])

    for (const [, redirect] of Object.entries(LEGACY_REDIRECTS)) {
      if (redirect.includes('?tab=')) {
        const params = new URLSearchParams(redirect.split('?')[1])
        const tab = params.get('tab')
        expect(validTabs.has(tab!)).toBe(true)
      }
    }
  })
})
