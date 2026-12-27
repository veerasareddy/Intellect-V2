// How a trade's exit reads in the log: an icon and words, never the icon alone (REQ-UI-047). The
// engine names the reason; a reason this table does not know is shown in words, never guessed
// from the profit or loss (V1 did that and could mislabel a stop as a target).
import type { Trade } from '@/contract/types'

interface ExitView { readonly icon: string; readonly label: string }
/** Every reason the engine can give (13 §2), each by its own name: a new one of the contract does not compile without one. */
const ENGINE: Readonly<Record<NonNullable<Trade['exit_reason']>, ExitView>> = {
  // The sell that protects the trade rests at the target, so its fill is the target reached.
  FILL_PROTECTION: { icon: '✅', label: 'Target' },
  SHIELD_REPRICE: { icon: '🛡', label: 'Shield target' },
  SOFT_STOP: { icon: '🛑', label: 'Soft stop' },
  TIME_STOP_PROFIT_LOCK: { icon: '🔒', label: 'Profit lock at the time stop' },
  EXTENSION_LOSS: { icon: '🛑', label: 'Loss limit of the extension' },
  HARD_STOP: { icon: '🛑', label: 'Hard stop' },
  MAX_HOLD: { icon: '⏱', label: 'Longest holding time' },
  STALE_SELL_RESCUE: { icon: '🛑', label: 'Rescue of a waiting sell' },
  LIQUIDATION_WINDOW: { icon: '🕐', label: 'Closed before expiry' },
  OWNER_MODIFY: { icon: '🔸', label: 'Owner modified exit' },
  OWNER_FLATTEN: { icon: '🔸', label: 'Closed by owner' },
  OWNER_LIMIT_EXIT: { icon: '🔸', label: 'Owner limit exit' },
}
const KNOWN: Readonly<Record<string, ExitView>> = {
  ...ENGINE,
  TARGET: { icon: '✅', label: 'Target' },
  PROFIT_LOCKED: { icon: '🔒', label: 'Profit locked' },
  DRY_RUN_AUTO_CLOSE: { icon: '🧪', label: 'Dry run close' },
  KILL_SWITCH: { icon: '🔴', label: 'Kill switch' },
}
const PATTERNS: readonly (readonly [RegExp, ExitView])[] = [
  [/HARD_STOP|STOP/, { icon: '🛑', label: 'Stop' }],
  [/SHIELD/, { icon: '🛡', label: 'Shield' }],
  [/EOD|END_OF_DAY/, { icon: '🕐', label: 'End of day' }],
  [/TIME|MAX_HOLD/, { icon: '⏱', label: 'Time limit' }],
]
const words = (code: string): string => code.toLowerCase().replace(/_/g, ' ').replace(/^\w/, (c) => c.toUpperCase())
export function exitView(reason: string | null): ExitView {
  if (reason === null || reason === '') return { icon: '—', label: 'Not recorded' }
  const known = KNOWN[reason]
  if (known) return known
  const pattern = PATTERNS.find(([re]) => re.test(reason))
  return pattern ? pattern[1] : { icon: '📋', label: words(reason) }
}
