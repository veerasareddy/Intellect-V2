import type { Asked } from '@/shared/useAsked'

/**
 * What stands under a figure that has no answer: it is being read, or it could not be. Null once an
 * answer is there, so only then may a figure say that there is nothing to count.
 */
/**
 * The question whose note is shown for figures that stand side by side: the first one, unless it is
 * in order and another of them, or the book they count, could not be asked again.
 */
export function oldAmong<T>(first: Asked<T>, others: readonly Asked<unknown>[]): Asked<unknown> {
  if (first.data === null || first.problem !== null) return first
  return others.find((other) => other.data !== null && other.problem !== null) ?? first
}

export function unread(asked: Asked<unknown>): string | null {
  if (asked.data !== null) return null
  return asked.problem === null ? 'Loading…' : 'Could not be read'
}
