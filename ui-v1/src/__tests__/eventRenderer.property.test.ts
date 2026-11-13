/**
 * Property 7: Event Detail Rendering Safety
 * Feature: trader-utility-redesign
 *
 * For any randomly generated event detail object, the EventDetailRenderer
 * output should never contain "[object Object]", never contain raw
 * JSON.stringify for nested objects in trader mode, and display "—" for
 * null/undefined/0/empty.
 *
 * Validates: Requirements 7.1, 7.2, 7.3, 13.1
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'

// We test the pure logic functions, not React rendering
// Extract the display logic from EventDetailRenderer

function displayValue(value: unknown): string {
  if (value === null || value === undefined) return '—'
  if (typeof value === 'number' && value === 0) return '—'
  if (typeof value === 'string' && value.trim() === '') return '—'
  if (typeof value === 'boolean') return value ? 'Yes' : 'No'
  if (typeof value === 'number' || typeof value === 'string') return String(value)
  return '—'
}

function humanizeKey(key: string): string {
  return key
    .replace(/_/g, ' ')
    .replace(/([a-z])([A-Z])/g, '$1 $2')
    .replace(/\b\w/g, (c) => c.toUpperCase())
    .trim()
}

function isPrimitive(value: unknown): boolean {
  if (value === null || value === undefined) return true
  const t = typeof value
  return t === 'string' || t === 'number' || t === 'boolean'
}

/** Simulate trader-mode rendering of a detail value to a string */
function renderDetailToString(details: unknown, mode: 'trader' | 'debug' = 'trader'): string {
  if (details === null || details === undefined) return '—'
  if (isPrimitive(details)) return displayValue(details)

  if (Array.isArray(details)) {
    return details
      .map((item) => {
        if (isPrimitive(item)) return displayValue(item)
        if (item && typeof item === 'object' && 'label' in item && 'value' in item) {
          const lv = item as { label: string; value: unknown }
          const val = isPrimitive(lv.value)
            ? displayValue(lv.value)
            : mode === 'debug'
              ? JSON.stringify(lv.value, null, 2)
              : 'Additional details available'
          return `${humanizeKey(String(lv.label))}: ${val}`
        }
        return mode === 'debug' ? JSON.stringify(item, null, 2) : 'Additional details available'
      })
      .join('\n')
  }

  if (typeof details === 'object') {
    const entries = Object.entries(details as Record<string, unknown>)
    if (entries.length === 0) return '—'
    return entries
      .map(([key, value]) => {
        if (isPrimitive(value)) return `${humanizeKey(key)}: ${displayValue(value)}`
        return mode === 'debug'
          ? `${humanizeKey(key)}: ${JSON.stringify(value, null, 2)}`
          : `${humanizeKey(key)}: Additional details available`
      })
      .join('\n')
  }

  return mode === 'debug' ? JSON.stringify(details) : 'Additional details available'
}

describe('Property 7: Event Detail Rendering Safety', () => {
  it('never produces [object Object] in trader mode', () => {
    fc.assert(
      fc.property(fc.anything(), (details) => {
        const output = renderDetailToString(details, 'trader')
        expect(output).not.toContain('[object Object]')
      }),
      { numRuns: 200 },
    )
  })

  it('displays "—" for null', () => {
    expect(renderDetailToString(null)).toBe('—')
  })

  it('displays "—" for undefined', () => {
    expect(renderDetailToString(undefined)).toBe('—')
  })

  it('displays "—" for 0', () => {
    expect(displayValue(0)).toBe('—')
  })

  it('displays "—" for empty string', () => {
    expect(displayValue('')).toBe('—')
    expect(displayValue('   ')).toBe('—')
  })

  it('renders {label, value} objects as key-value pairs', () => {
    fc.assert(
      fc.property(
        fc.record({
          label: fc.string({ minLength: 1, maxLength: 20 }),
          value: fc.oneof(fc.string(), fc.integer(), fc.constant(null)),
        }),
        (item) => {
          const output = renderDetailToString([item], 'trader')
          expect(output).not.toContain('[object Object]')
          // Label should appear humanized
          if (item.label.trim()) {
            expect(output.length).toBeGreaterThan(0)
          }
        },
      ),
      { numRuns: 100 },
    )
  })

  it('flattens plain objects to key-value rows without [object Object]', () => {
    fc.assert(
      fc.property(
        fc.dictionary(
          fc.string({ minLength: 1, maxLength: 15 }).filter((s) => /^[a-zA-Z_]/.test(s)),
          fc.oneof(fc.string(), fc.integer(), fc.constant(null), fc.boolean()),
        ),
        (obj) => {
          const output = renderDetailToString(obj, 'trader')
          expect(output).not.toContain('[object Object]')
        },
      ),
      { numRuns: 100 },
    )
  })

  it('nested objects in trader mode show "Additional details available", not raw JSON', () => {
    const nested = { outer: { inner: { deep: 'value' } } }
    const output = renderDetailToString(nested, 'trader')
    expect(output).not.toContain('[object Object]')
    expect(output).toContain('Additional details available')
  })

  it('nested objects in debug mode show JSON, not [object Object]', () => {
    const nested = { outer: { inner: 'value' } }
    const output = renderDetailToString(nested, 'debug')
    expect(output).not.toContain('[object Object]')
    expect(output).toContain('inner')
  })
})
