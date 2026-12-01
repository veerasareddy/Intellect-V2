import { formatMoney } from '@/shared/money'
/** A live-account action must read as real money (REQ-UI-050): red, and it begins with REAL ORDER. */
export const isReal = (environment: string, dryRun: boolean): boolean => environment.toLowerCase().startsWith('live') && !dryRun
export const confirmText = (real: boolean, text: string): string => (real ? `REAL ORDER. ${text}` : text)
/**
 * The words for an accepted command. When the engine put the owner's price onto the instrument's tick grid, it
 * says so: the owner typed one price and the order rests at another, and must be told.
 */
export function acceptedText(label: string, currency: string | null, requested?: number, applied?: number): string {
  const base = `${label}: accepted by the engine.`
  if (requested === undefined || applied === undefined || Math.abs(requested - applied) < 1e-9) return base
  return `${base} You asked for ${formatMoney(requested, currency, { decimals: 4 })}; the order rests at ${formatMoney(applied, currency, { decimals: 4 })}, the nearest price the market allows.`
}
