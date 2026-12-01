type Parsed = { readonly ok: true; readonly value: number } | { readonly ok: false; readonly message: string }
/** A price typed by the owner. Empty, not a number, or not above zero is refused with a reason. */
export function parsePrice(text: string): Parsed {
  const trimmed = text.trim()
  if (trimmed === '') return { ok: false, message: 'Enter a price.' }
  if (!/^\d+(\.\d{1,4})?$/.test(trimmed)) return { ok: false, message: 'Use a number such as 2.45, with up to four decimals.' }
  const value = Number(trimmed)
  return value > 0 ? { ok: true, value } : { ok: false, message: 'The price must be above zero.' }
}
export function parseQuantity(text: string): Parsed {
  const trimmed = text.trim()
  if (!/^\d+$/.test(trimmed)) return { ok: false, message: 'Use a whole number of contracts.' }
  const value = Number(trimmed)
  return value >= 1 ? { ok: true, value } : { ok: false, message: 'At least one contract.' }
}
