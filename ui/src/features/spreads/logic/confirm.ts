// The confirmation step of a new spread: whether the numbers moved between the review and the send, and the sentence the owner
// confirms. If anything the owner agreed to changed, nothing is sent and the new numbers are shown (REQ-UI-019).
import type { SpreadPreflight } from '@/data/spreads'
import { money, netText, spreadCount } from './format'
type Resolved = SpreadPreflight['resolved']
/** True when the quantity or the side differs from what the owner reviewed, or the net price moved by more than one tick. */
export const hasMoved = (reviewed: Resolved, now: Resolved, tick: number): boolean =>
  reviewed.qty !== now.qty || reviewed.credit !== now.credit || Math.abs(reviewed.net - now.net) > tick + 1e-9
interface Summary { readonly action: string; readonly price: string; readonly risk: string; readonly profit: string }
/** "Sell 3 spreads" at "$1.05 credit", with the most it can lose and make, each in the instrument's currency. */
export function summaryOf(r: Resolved, currency: string): Summary {
  return {
    action: `${r.credit ? 'Sell' : 'Buy'} ${spreadCount(r.qty)}`,
    price: `at ${netText(r.net, r.credit, currency)} each`,
    risk: `Most you can lose ${money(r.max_loss, currency)}`,
    profit: r.max_profit === null ? 'Profit is not capped' : `most you can make ${money(r.max_profit, currency)}`,
  }
}
