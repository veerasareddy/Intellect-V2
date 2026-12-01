// How a decision's gates read. The order and names are fixed by REQ-SIG-006; the engine serves the
// gate ids and the values each gate compared. Unknown ids and values are shown, never dropped.
import type { Decision, Gate } from '@/data/decisions'
const LABEL: Readonly<Record<string, string>> = {
  session_window: 'Session and trade window', signal_cooling: 'Signal cooling', strategy_rules: 'Strategy rules',
  strike_selection: 'Strike selection', vog: 'VOG', sizing: 'Sizing', risk_rails: 'Risk rails', mode: 'Mode',
}
const words = (id: string): string => id.replace(/_/g, ' ').replace(/^\w/, (c) => c.toUpperCase())
export const gateLabel = (id: string): string => LABEL[id] ?? words(id)
export const RESULT_MARK: Readonly<Record<Gate['result'], string>> = { PASS: '✓', FAIL: '✕', SKIP: '–' }
/** The first gate that failed: the reason a signal did not become a trade. */
export const failingGate = (decision: Decision): Gate | null => decision.gates.find((g) => g.result === 'FAIL') ?? null
/** One value as text. Lists are joined; anything structured is shown compactly rather than hidden. */
export function valueText(value: unknown): string {
  if (value === null || value === undefined) return '—'
  if (typeof value === 'string') return value
  if (typeof value === 'number' || typeof value === 'boolean') return String(value)
  if (Array.isArray(value)) return value.map(valueText).join(', ') || '—'
  return JSON.stringify(value)
}
export const gateValues = (gate: Gate): readonly (readonly [string, string])[] =>
  Object.entries(gate.values).map(([key, value]) => [words(key), valueText(value)] as const)
