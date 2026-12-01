import { describe, expect, it } from 'vitest'
import { clampPage, pageCount, pageOf } from './paginate'
const items = Array.from({ length: 45 }, (_, i) => i)
describe('paginate', () => {
  it('counts pages, with one page for an empty list', () => {
    expect([pageCount(45, 20), pageCount(40, 20), pageCount(0, 20)]).toEqual([3, 2, 1])
  })
  it('slices a page and keeps a page number inside the list', () => {
    expect(pageOf(items, 2, 20)).toEqual([40, 41, 42, 43, 44])
    expect(pageOf(items, 9, 20)).toEqual([40, 41, 42, 43, 44])
    expect(pageOf(items, -3, 20)[0]).toBe(0)
    expect(clampPage(5, 0, 20)).toBe(0)
  })
})
