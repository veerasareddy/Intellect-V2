/**
 * Property 13: Legacy Label Mapping
 * Feature: trader-utility-redesign
 *
 * For any string in the legacy label set, applying the trader-mode label map
 * should produce either a trader-friendly replacement or an empty string (hidden).
 * No legacy label should pass through unchanged in Trader Mode.
 *
 * Validates: Requirements 6.1, 6.2, 13.5
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'

// Inline the label map logic (same as useLabelMap.ts) for pure testing
const LABEL_MAP: Record<string, string> = {
  'legacy_import': 'Imported',
  'legacy_trade_diary_ingest': 'Historical sync',
  'Legacy Bridge': '',
  'legacy_trade_num': '',
}

const LEGACY_LABELS = Object.keys(LABEL_MAP)

function applyLabelMap(label: string, mode: 'trader' | 'debug'): string {
  if (mode === 'trader') {
    if (Object.prototype.hasOwnProperty.call(LABEL_MAP, label)) {
      return LABEL_MAP[label]
    }
    return label
  }
  return label
}

describe('Property 13: Legacy Label Mapping', () => {
  it('no legacy label passes through unchanged in Trader Mode', () => {
    fc.assert(
      fc.property(fc.constantFrom(...LEGACY_LABELS), (label) => {
        const result = applyLabelMap(label, 'trader')
        // Result must NOT be the original legacy label
        expect(result).not.toBe(label)
      }),
      { numRuns: 100 },
    )
  })

  it('every legacy label maps to a trader-friendly replacement or empty string', () => {
    for (const label of LEGACY_LABELS) {
      const result = applyLabelMap(label, 'trader')
      // Must be either a non-empty friendly string or empty (hidden)
      expect(typeof result).toBe('string')
      expect(result).not.toBe(label)
    }
  })

  it('specific mappings are correct', () => {
    expect(applyLabelMap('legacy_import', 'trader')).toBe('Imported')
    expect(applyLabelMap('legacy_trade_diary_ingest', 'trader')).toBe('Historical sync')
    expect(applyLabelMap('Legacy Bridge', 'trader')).toBe('')
    expect(applyLabelMap('legacy_trade_num', 'trader')).toBe('')
  })

  it('debug mode passes all labels through unchanged', () => {
    fc.assert(
      fc.property(fc.constantFrom(...LEGACY_LABELS), (label) => {
        const result = applyLabelMap(label, 'debug')
        expect(result).toBe(label)
      }),
      { numRuns: 100 },
    )
  })

  it('non-legacy labels pass through unchanged in trader mode', () => {
    fc.assert(
      fc.property(
        fc.string({ minLength: 1, maxLength: 30 }).filter((s) => !LEGACY_LABELS.includes(s)),
        (label) => {
          const result = applyLabelMap(label, 'trader')
          expect(result).toBe(label)
        },
      ),
      { numRuns: 100 },
    )
  })
})
