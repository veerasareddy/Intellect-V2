import { useNow } from './useNow'

/** How old a quote is now: its age when it came, and the time since. */
export function useQuoteAge(ageMs: number | null, came: number | undefined): number | null {
  const now = useNow(1000).getTime()
  return ageMs === null || came === undefined ? ageMs : ageMs + Math.max(0, now - came)
}
