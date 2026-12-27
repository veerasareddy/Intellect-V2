import { useEffect } from 'react'
import type { Staged } from './useOrderFlow'
interface Guards { readonly staged: Staged | null; readonly sending: boolean; readonly choices: string | null; readonly armWindowS: number; readonly lock: string | null; readonly clear: (why: string) => void }
/**
 * A staged order is dropped, with the reason, when the owner changes the ticket under it or when an armed order outlives its
 * window. A price that moves by itself leaves it staged: it shows, and would send, the numbers it was staged with. While the
 * order is being sent it is no longer the guards' to take back: they never say "Nothing was sent" about it.
 */
export function useStagedGuards({ staged, sending, choices, armWindowS, lock, clear }: Guards): void {
  useEffect(() => {
    if (!sending && staged && lock !== null) clear(`${lock} The order was cancelled. Nothing was sent.`)
  }, [staged, sending, lock, clear])
  useEffect(() => {
    if (!sending && staged && staged.choices !== choices) clear('The ticket changed, so the order was cancelled. Nothing was sent.')
  }, [staged, sending, choices, clear])
  useEffect(() => {
    if (sending || staged?.mode !== 'armed') return
    const timer = setTimeout(() => { clear('Disarmed: the arm window passed. Nothing was sent.') }, armWindowS * 1000)
    return () => { clearTimeout(timer) }
  }, [staged, sending, armWindowS, clear])
}
