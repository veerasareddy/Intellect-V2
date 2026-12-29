// The decimal texts of the settings (19 §1): moved by a power of ten and compared as digits, never
// through a float. The manifest gives each number a factor, and the page shows the stored value
// times it (18, the words of a setting).
interface Parts { readonly negative: boolean; readonly digits: string; readonly places: number }
const DECIMAL = /^([+-]?)(\d+)(?:\.(\d+))?$/
function parts(text: string): Parts | null {
  const found = DECIMAL.exec(text.trim())
  if (found === null) return null
  const [, sign = '', whole = '', fraction = ''] = found
  return { negative: sign === '-', digits: `${whole}${fraction}`, places: fraction.length }
}
/** The digits with their point after `places` of them, without a zero that says nothing. */
function written({ negative, digits, places }: Parts): string {
  const padded = digits.padStart(places + 1, '0')
  const whole = padded.slice(0, padded.length - places).replace(/^0+(?=\d)/, '')
  const fraction = padded.slice(padded.length - places).replace(/0+$/, '')
  const text = fraction === '' ? whole : `${whole}.${fraction}`
  return negative && text !== '0' ? `-${text}` : text
}
/** The text times 10 to the power `by`, or null where it is no decimal. */
export function shifted(text: string, by: number): string | null {
  const one = parts(text)
  if (one === null) return null
  const places = one.places - by
  return written(places < 0 ? { ...one, digits: one.digits + '0'.repeat(-places), places: 0 } : { ...one, places })
}
/** The power of ten that a factor stands for ("100" and "100.00" are 2, "0.001" is -3), or null for any other. */
export function powerOf(factor: string): number | null {
  const plain = factor.includes('.') ? factor.replace(/0+$/, '').replace(/\.$/, '') : factor
  const one = /^1(0*)$/.exec(plain)
  if (one !== null) return one[1]?.length ?? 0
  const small = /^0\.(0*)1$/.exec(plain)
  return small === null ? null : -((small[1]?.length ?? 0) + 1)
}
/** Both as whole numbers of the same smallest place, so that their digits compare. */
function aligned(a: Parts, b: Parts): [bigint, bigint] | null {
  const places = Math.max(a.places, b.places)
  const whole = (p: Parts): bigint => (p.negative ? -1n : 1n) * BigInt(p.digits + '0'.repeat(places - p.places))
  return [whole(a), whole(b)]
}
/** Whether `a` is below, equal to or above `b`; null where one is no decimal. */
export function compared(a: string, b: string): -1 | 0 | 1 | null {
  const [one, other] = [parts(a), parts(b)]
  const both = one === null || other === null ? null : aligned(one, other)
  if (both === null) return null
  return both[0] < both[1] ? -1 : both[0] > both[1] ? 1 : 0
}
/** Whether the text is a decimal with nothing after its point. */
export const isWhole = (text: string): boolean => {
  const one = parts(text)
  return one !== null && /^0*$/.test(one.digits.slice(one.digits.length - one.places))
}
