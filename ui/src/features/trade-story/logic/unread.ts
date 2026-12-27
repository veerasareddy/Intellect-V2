import type { Asked } from '@/shared/useAsked'

/**
 * What stands under a figure that has no answer: it is being read, or it could not be. Null once an
 * answer is there, so only then may a figure say that there is nothing to count.
 */
export function unread(asked: Asked<unknown>): string | null {
  if (asked.data !== null) return null
  return asked.problem === null ? 'Loading…' : 'Could not be read'
}
