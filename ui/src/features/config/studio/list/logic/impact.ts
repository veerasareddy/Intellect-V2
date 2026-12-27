// What an archive affects, in plain words (12 §9.9). The engine's answer decides; nothing is added.
import type { ArchiveImpact } from '@/contract/types'
import { plainName, STATE_WORDS } from './view'

type Reference = ArchiveImpact['referenced_by'][number]
const listens = (s: Reference): boolean => s.state === 'ACTIVE' || s.state === 'PAUSED'
const named = (all: readonly Reference[]): string => all.map((s) => `${plainName(s.name)} (${STATE_WORDS[s.state]})`).join(', ')
const many = (n: number, one: string): string => `${String(n)} ${n === 1 ? one : `${one}s`}`

/** The engine refuses the archive of a scanner while a strategy that is on or paused lists it. */
export const blocked = (impact: ArchiveImpact): boolean => impact.kind === 'SCANNER' && impact.referenced_by.some(listens)

export function impactLines(impact: ArchiveImpact): readonly string[] {
  const using = impact.referenced_by.filter(listens)
  const others = impact.referenced_by.filter((s) => !listens(s))
  const { open_trades, working_orders } = impact.open
  // Every version is kept (12 §9.9). The engine's figure is the highest number, which drafts take too,
  // so it is not shown beside a history that lists what was applied.
  const { decisions, trades } = impact.history_kept
  return [
    ...(using.length === 0 ? [] : [`These strategies listen to it: ${named(using)}. Archive them first.`]),
    ...(others.length === 0 ? [] : [`Also named by: ${named(others)}.`]),
    ...(impact.kind === 'SCANNER' && impact.referenced_by.length === 0 ? ['No strategy listens to it.'] : []),
    ...(impact.alert_routes.length === 0 ? [] : [`Alerts that name it: ${impact.alert_routes.join(', ')}.`]),
    // 12 §9.5: the unfilled entry of an archived strategy is cancelled.
    ...(impact.kind === 'STRATEGY' ? ['An entry that is not filled yet is cancelled.'] : []),
    ...(impact.kind === 'STRATEGY' || open_trades > 0 || working_orders > 0
      ? [`${many(open_trades, 'open trade')} and ${many(working_orders, 'working order')} now. An open trade keeps its protection and finishes under the version it entered with.`] : []),
    `Kept for you: every version, ${many(decisions, 'decision')} and ${many(trades, 'trade')}.`,
  ]
}
