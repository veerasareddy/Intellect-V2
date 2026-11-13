/**
 * Tests for GatesPanel's `normalizeGates`.
 *
 * `gates` is a JSON TEXT column. The config API used to serve it raw, and the
 * panel treated it as an object:
 *
 *   Object.keys("{}")            -> ["0","1"]   → badge read "2 ACTIVE"
 *   {..."{}"}                    -> {0:"{",1:"}"} → an edit would persist garbage
 *
 * The backend now parses it, and this helper is the second line of defence so
 * no producer can reintroduce either symptom.
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'

import { normalizeGates } from '../components/config/sections/GatesPanel'

describe('normalizeGates — the reported bug', () => {
  it('empty JSON string reports zero active gates, not two', () => {
    const gates = normalizeGates('{}')
    expect(gates).toEqual({})
    expect(Object.keys(gates)).toHaveLength(0)
  })

  it('a real gates string keeps its true key count', () => {
    const raw = '{"circuit_breaker": {"consec_loss_count": 2, "consec_loss_pause_minutes": 45}}'
    const gates = normalizeGates(raw)
    expect(Object.keys(gates)).toHaveLength(1)
    expect(gates.circuit_breaker?.consec_loss_count).toBe(2)
  })

  it('spreading the result never yields character-indexed keys', () => {
    const spread = { ...normalizeGates('{}') }
    expect(spread).not.toHaveProperty('0')
    expect(spread).not.toHaveProperty('1')
    expect(spread).toEqual({})
  })
})

describe('normalizeGates — object passthrough', () => {
  it('passes a real object through unchanged', () => {
    const input = { vix: { min_entry: 18 } }
    expect(normalizeGates(input)).toBe(input)
  })

  it('treats empty object as clean', () => {
    expect(Object.keys(normalizeGates({}))).toHaveLength(0)
  })
})

describe('normalizeGates — empty and invalid input', () => {
  it.each([null, undefined, '', '   '])('%p becomes an empty object', input => {
    expect(normalizeGates(input as never)).toEqual({})
  })

  it.each(['not json', '{unclosed', '{"a":}'])('malformed %p becomes an empty object', input => {
    expect(normalizeGates(input)).toEqual({})
  })

  it.each(['[1,2]', '"a string"', '42', 'true', 'null'])(
    'non-object JSON %p becomes an empty object',
    input => {
      expect(normalizeGates(input)).toEqual({})
    },
  )

  it('rejects arrays passed as objects', () => {
    expect(normalizeGates([] as never)).toEqual({})
    expect(normalizeGates([{ vix: 1 }] as never)).toEqual({})
  })
})

describe('normalizeGates — invariants', () => {
  it('always returns a non-array object for any input', () => {
    fc.assert(
      fc.property(fc.anything(), input => {
        const out = normalizeGates(input as never)
        expect(typeof out).toBe('object')
        expect(out).not.toBeNull()
        expect(Array.isArray(out)).toBe(false)
      }),
    )
  })

  it('round-trips any serialized gates object', () => {
    const gateObj = fc.dictionary(
      fc.constantFrom('vix', 'session', 'bias', 'whipsaw', 'circuit_breaker'),
      fc.dictionary(fc.string({ minLength: 1 }), fc.oneof(fc.integer(), fc.boolean())),
    )
    fc.assert(
      fc.property(gateObj, obj => {
        expect(normalizeGates(JSON.stringify(obj))).toEqual(obj)
      }),
    )
  })

  it('key count of a serialized object matches the original', () => {
    fc.assert(
      fc.property(
        fc.dictionary(
          fc.constantFrom('vix', 'session', 'bias', 'whipsaw', 'circuit_breaker'),
          fc.constant({ enabled: true }),
        ),
        obj => {
          expect(Object.keys(normalizeGates(JSON.stringify(obj)))).toHaveLength(
            Object.keys(obj).length,
          )
        },
      ),
    )
  })
})
