/**
 * Spread ticket truth (operator report 2026-10-27).
 *  - ES spread @ $8.25 was rejected by IBKR (Error 110): ES option prices between
 *    $5 and $20 are on a 0.10 grid; the page stepped prices by a flat 0.25.
 *  - MKT was clicked but the submit callback did not depend on orderType, so a
 *    stale closure could send the previous order type.
 */
import { describe, it, expect } from 'vitest'
import * as fs from 'fs'
import * as path from 'path'
import { getTickSize, snapToTick } from '../pages/SpreadManagerPage'

describe('spread price grid', () => {
  it('uses the same price bands as the backend / IBKR market rules', () => {
    expect(getTickSize('ES', 3.1)).toBe(0.05)
    expect(getTickSize('ES', 8.25)).toBe(0.10)
    expect(getTickSize('ES', 23)).toBe(0.25)
    expect(getTickSize('ES', 120)).toBe(0.50)
    expect(getTickSize('SPX', 2.5)).toBe(0.05)
    expect(getTickSize('SPX', 3.1)).toBe(0.10)
    expect(getTickSize('SPY', 1)).toBe(0.01)
  })
  it('stepping never leaves an off-grid price', () => {
    expect(snapToTick(8.25 - 0.10, 0.10)).toBeCloseTo(8.2, 10)
    expect(snapToTick(7.0 + 0.10, 0.10)).toBeCloseTo(7.1, 10)
  })
})

describe('SpreadPanel submit sees the selected order type', () => {
  it('handleSubmit depends on orderType', () => {
    const src = fs.readFileSync(path.resolve(__dirname, '../components/manual-orders/SpreadPanel.tsx'), 'utf8')
    const m = src.match(/const handleSubmit = useCallback\([\s\S]*?\n  \}, \[([^\]]*)\]\)/)
    expect(m, 'handleSubmit useCallback not found').toBeTruthy()
    expect(m![1]).toContain('orderType')
  })
})
