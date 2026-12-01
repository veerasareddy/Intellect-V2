import type { Gate, ScannerGroup, StrategyBody, StrategyPart } from '@/data/studio'
export type Side = 'CALL' | 'PUT'
type Presets = StrategyPart['presets']
const OFF: Gate = { preset: 'OFF', root: { op: 'ALL', items: [] } }
/** The sides a strategy trades: calls, puts, or both. Nothing before the owner has chosen. */
export const sidesOf = (direction: StrategyBody['direction']): readonly Side[] => (direction === 'CALL' ? ['CALL'] : direction === 'PUT' ? ['PUT'] : direction === 'BOTH' ? ['CALL', 'PUT'] : [])
/** Choosing the sides gives each new side a market gate that is off; a side already set up keeps its gate. */
export function setDirection(body: StrategyBody, direction: NonNullable<StrategyBody['direction']>): StrategyBody {
  const only_if = Object.fromEntries(sidesOf(direction).map((s) => [s, body.only_if[s] ?? OFF]))
  return { ...body, direction, only_if }
}
/** Listening to a scanner, or not any more. The order the owner picked them in is kept. */
export const toggleScanner = (body: StrategyBody, id: string): StrategyBody => ({ ...body, scanner_ids: body.scanner_ids.includes(id) ? body.scanner_ids.filter((x) => x !== id) : [...body.scanner_ids, id] })
export type GateName = Side | 'CONFIRM'
const presetRoot = (presets: Presets, gate: GateName, preset: 'STANDARD' | 'STRICT'): ScannerGroup => (gate === 'CONFIRM' ? presets.confirm[preset] : presets.only_if[gate][preset])
/** The gate of one place, as stored. */
export const gateOf = (body: StrategyBody, gate: GateName): Gate => (gate === 'CONFIRM' ? body.confirm : (body.only_if[gate] ?? OFF))
/** Replace one gate and leave every other setting as it was. */
function withGate(body: StrategyBody, gate: GateName, next: Gate): StrategyBody {
  return gate === 'CONFIRM' ? { ...body, confirm: { ...body.confirm, ...next } } : { ...body, only_if: { ...body.only_if, [gate]: next } }
}
/** Choosing a preset fills the gate with its conditions; Off empties it; Custom keeps the conditions as they are, now free to change. */
export function choosePreset(body: StrategyBody, gate: GateName, preset: Gate['preset'], presets: Presets): StrategyBody {
  const now = gateOf(body, gate)
  if (preset === 'STANDARD' || preset === 'STRICT') return withGate(body, gate, { preset, root: presetRoot(presets, gate, preset) })
  return withGate(body, gate, preset === 'OFF' ? OFF : { preset, root: now.root })
}
/** Changing any condition of a gate makes it Custom, so the name on screen is always true. */
export const editConditions = (body: StrategyBody, gate: GateName, root: ScannerGroup): StrategyBody => withGate(body, gate, { preset: 'CUSTOM', root })
type Window = StrategyBody['windows'][number]
export const setWindow = (body: StrategyBody, index: number, next: Window): StrategyBody => ({ ...body, windows: body.windows.map((w, i) => (i === index ? next : w)) })
export const removeWindow = (body: StrategyBody, index: number): StrategyBody => ({ ...body, windows: body.windows.filter((_, i) => i !== index) })
const clock = (minutes: number): string => `${String(Math.floor(minutes / 60)).padStart(2, '0')}:${String(minutes % 60).padStart(2, '0')}`
const minutesOf = (hhmm: string): number => { const m = /^([01]\d|2[0-3]):([0-5]\d)$/.exec(hhmm); return m === null ? Number.NaN : Number(m[1]) * 60 + Number(m[2]) }
/** A new window begins where the last one ends and runs an hour, never past the end of the day. */
export function addWindow(body: StrategyBody): StrategyBody {
  const end = Math.max(0, ...body.windows.map((w) => minutesOf(w.to)).filter((m) => Number.isFinite(m)))
  const from = Math.min(end, 23 * 60 + 58)
  return { ...body, windows: [...body.windows, { from: clock(from), to: clock(Math.min(from + 60, 23 * 60 + 59)) }] }
}
/** Where a window sits on the strip from 09:00 to 16:30, as percentages; nothing for a window that is not a valid span or lies outside it. */
export function stripSpan(w: Window): { left: number; width: number } | null {
  const from = minutesOf(w.from)
  const to = minutesOf(w.to)
  const START = 9 * 60
  const END = 16 * 60 + 30
  if (!(from < to) || to <= START || from >= END) return null
  const a = Math.max(from, START)
  const b = Math.min(to, END)
  return { left: ((a - START) / (END - START)) * 100, width: ((b - a) / (END - START)) * 100 }
}
