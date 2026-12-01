import type { AdjustKind } from '@/data/wealth'
export type OwnerKind = 'WITHDRAWAL' | AdjustKind
const MIN_REASON = 5
type Checked = { readonly ok: true; readonly amount: string; readonly reason: string } | { readonly ok: false; readonly message: string }
const POSITIVE = /^\d+(\.\d{1,2})?$/
const SIGNED = /^-?\d+(\.\d{1,2})?$/
const isZero = (text: string): boolean => Number(text) === 0
/**
 * What the owner typed, checked before anything is sent: a plain amount in cents, never zero, positive for a
 * withdrawal, and a reason of at least five characters (every wealth change is audited). A reset takes no amount:
 * the engine posts the difference to the seed. The engine checks the same rules again and has the final word.
 */
export function checkOwnerForm(kind: OwnerKind, amount: string, reason: string): Checked {
  const why = reason.trim()
  if (why.length < MIN_REASON) return { ok: false, message: `Say why, in at least ${String(MIN_REASON)} characters. Every wealth change is audited.` }
  if (kind === 'RESET') return { ok: true, amount: '', reason: why }
  const typed = amount.trim()
  if (!(kind === 'WITHDRAWAL' ? POSITIVE : SIGNED).test(typed)) {
    return { ok: false, message: kind === 'WITHDRAWAL' ? 'Enter the amount as a positive number, up to two decimals.' : 'Enter the amount as a number, up to two decimals. Use a minus sign to take money out.' }
  }
  if (isZero(typed)) return { ok: false, message: 'The amount must be other than zero.' }
  return { ok: true, amount: typed, reason: why }
}
