export const pageCount = (total: number, size: number): number => Math.max(1, Math.ceil(total / size))
/** The page, counted from 0, clamped into the pages that exist. */
export const clampPage = (page: number, total: number, size: number): number => Math.min(Math.max(0, page), pageCount(total, size) - 1)
export function pageOf<T>(items: readonly T[], page: number, size: number): readonly T[] {
  const at = clampPage(page, items.length, size)
  return items.slice(at * size, (at + 1) * size)
}
