// The Manual page's keys (REQ-UI-021). A pure map from a key press to what it means, so the whole table is tested without a
// browser. Keys are ignored while the owner types in a field (decided by the caller) and with Ctrl, Alt or Cmd held.
export type HotAction =
  | { readonly kind: 'delta'; readonly index: number }
  | { readonly kind: 'right'; readonly right: 'C' | 'P' }
  | { readonly kind: 'strike'; readonly step: 1 | -1 }
  | { readonly kind: 'instrument'; readonly step: 1 | -1 }
  | { readonly kind: 'arm' } | { readonly kind: 'send' } | { readonly kind: 'escape' }
  | { readonly kind: 'exit' } | { readonly kind: 'cancelAll' } | { readonly kind: 'flattenAll' } | { readonly kind: 'legend' }
export interface KeyPress { readonly key: string; readonly shiftKey: boolean; readonly ctrlKey: boolean; readonly metaKey: boolean; readonly altKey: boolean }
const DIGITS: Readonly<Record<string, number>> = { '1': 0, '2': 1, '3': 2, '4': 3, '5': 4 }
function shifted(key: string): HotAction | null {
  if (key === 'x') return { kind: 'cancelAll' }
  if (key === 'f') return { kind: 'flattenAll' }
  return key === '?' ? { kind: 'legend' } : null
}
const PLAIN: Readonly<Record<string, HotAction>> = {
  c: { kind: 'right', right: 'C' }, p: { kind: 'right', right: 'P' },
  arrowup: { kind: 'strike', step: -1 }, arrowdown: { kind: 'strike', step: 1 }, arrowleft: { kind: 'instrument', step: -1 }, arrowright: { kind: 'instrument', step: 1 },
  b: { kind: 'arm' }, enter: { kind: 'send' }, escape: { kind: 'escape' }, x: { kind: 'exit' }, '?': { kind: 'legend' },
}
function plain(key: string): HotAction | null {
  const digit = DIGITS[key]
  return digit === undefined ? (PLAIN[key] ?? null) : { kind: 'delta', index: digit }
}
/** What a key press means on the Manual page, or null when it means nothing here. */
export function hotActionFor(e: KeyPress): HotAction | null {
  if (e.ctrlKey || e.metaKey || e.altKey) return null
  const key = e.key.toLowerCase()
  return e.shiftKey ? shifted(key) : plain(key)
}
/** The keys, in the order the legend lists them. */
export const LEGEND: readonly (readonly [string, string])[] = [
  ['1 – 5', 'Delta preset 0.10 to 0.50'], ['C / P', 'Call or put'], ['↑ / ↓', 'Previous or next strike'], ['← / →', 'Previous or next instrument'],
  ['B', 'Arm the order (shows the full summary)'], ['Enter', 'Send the armed order'], ['Esc', 'Disarm, or close a dialog'],
  ['X', 'Exit the selected position (asks first)'], ['Shift + X', 'Cancel every working order (asks first)'], ['Shift + F', 'Close every position (asks first)'], ['?', 'Show or hide this list'],
]
