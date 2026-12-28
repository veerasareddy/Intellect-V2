// CSV text for an export. A cell that a spreadsheet could read as a formula is prefixed so it stays
// text (CSV injection): values come from the engine, but strategy and scanner names are user-defined.
const FORMULA_START = /^[=+\-@\t\r]/
/** The engine writes amounts as text: a loss stays a number that a spreadsheet can add up. */
const PLAIN_DECIMAL = /^-?\d+(\.\d+)?$/
function cell(value: string | number | null | undefined): string {
  if (value === null || value === undefined) return ''
  const text = typeof value === 'number' ? String(value) : value
  const safe = typeof value === 'string' && FORMULA_START.test(text) && !PLAIN_DECIMAL.test(text) ? `'${text}` : text
  return /[",\n\r]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe
}
export function toCsv(header: readonly string[], rows: readonly (readonly (string | number | null | undefined)[])[]): string {
  return [header, ...rows].map((row) => row.map(cell).join(',')).join('\r\n') + '\r\n'
}
