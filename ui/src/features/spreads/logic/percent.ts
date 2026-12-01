/** A percentage typed by the owner: a positive number up to 1000, or null while it is not one. */
export function readPercent(text: string): number | null {
  const t = text.trim()
  if (!/^\d+(\.\d{1,2})?$/.test(t)) return null
  const n = Number(t)
  return n > 0 && n <= 1000 ? n : null
}
/** The take-profit and stop-loss shares worth offering as one-tap choices. */
export const TAKE_PROFIT_PRESETS: readonly number[] = [25, 50, 75, 100]
export const STOP_LOSS_PRESETS: readonly number[] = [50, 100, 150, 200]
export const STOP_LOSS_PRESETS_DEBIT: readonly number[] = [25, 50, 75, 100]
/** A percentage moved by `delta` points, kept between 1 and 1000. Text that is not a percentage steps from `fallback`. */
export function stepPercent(text: string, delta: number, fallback: number): string {
  const base = readPercent(text) ?? fallback
  return String(Math.min(1000, Math.max(1, Math.round((base + delta) * 100) / 100)))
}
