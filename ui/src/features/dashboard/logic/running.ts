import type { DefinitionList, DefinitionRow } from '@/data/studio'
import type { PortfolioTrade } from '@/data/portfolio'
export interface Running { readonly active: readonly DefinitionRow[]; readonly paused: number; readonly drafts: number; readonly line: string }
const word = (n: number, one: string, many: string): string => `${String(n)} ${n === 1 ? one : many}`
/** What is running right now: the active scanners and strategies, how many are paused or in draft, and one sentence that says it. Retired ones are not counted. */
export function runningNow(list: DefinitionList | null): Running | null {
  if (list === null) return null
  const active = list.definitions.filter((d) => d.state === 'ACTIVE')
  const scanners = active.filter((d) => d.kind !== 'STRATEGY').length
  const strategies = active.length - scanners
  const paused = list.definitions.filter((d) => d.state === 'PAUSED').length
  const drafts = list.definitions.filter((d) => d.state === 'DRAFT').length
  const line = active.length === 0 ? 'Nothing is running.' : `${word(scanners, 'scanner', 'scanners')} and ${word(strategies, 'strategy', 'strategies')} running.`
  return { active, paused, drafts, line: `${line}${paused > 0 ? ` ${String(paused)} ${paused === 1 ? 'is' : 'are'} paused.` : ''}` }
}
/** The last closed trades, newest first. */
export const lastClosed = (trades: readonly PortfolioTrade[], n = 5): PortfolioTrade[] => [...trades].sort((a, b) => Date.parse(b.closed_at) - Date.parse(a.closed_at)).slice(0, n)
