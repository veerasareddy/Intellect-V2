// How the engine's decimal texts are written on a page. Writing only: nothing is added, compared or
// averaged here, and a value that is absent is "—", never zero.
const MINUS = '\u2212'

const writers = new Map<number, Intl.NumberFormat>()
function writer(places: number): Intl.NumberFormat {
  let one = writers.get(places)
  if (one === undefined) {
    one = new Intl.NumberFormat('en-US', { minimumFractionDigits: places, maximumFractionDigits: places })
    writers.set(places, one)
  }
  return one
}

/** "5971.43" → "5,971.43", with a true minus sign. */
export function written(text: string | null, places = 2): string {
  if (text === null) return '—'
  const value = Number(text)
  return `${value < 0 ? MINUS : ''}${writer(places).format(Math.abs(value))}`
}

/** A change, with its sign: "+15.77" and "−0.49". */
export const signedWritten = (text: string | null, places = 2): string => (text === null ? '—' : `${Number(text) > 0 ? '+' : ''}${written(text, places)}`)

/** A share of one as a percentage: "0.1552" → "15.5%". */
export const percentWritten = (text: string | null, places = 1): string => (text === null ? '—' : `${written(String(Number(text) * 100), places)}%`)

/** A share that opens something is written downwards, so 99.999 % never reads as 100 %. */
export function percentDown(text: string | null): string {
  if (text === null) return '—'
  // The share is a decimal of at most six places: its text is shifted, so no float rounds it up.
  const [whole = '0', fraction = ''] = text.split('.')
  const digits = `${whole}${fraction.padEnd(6, '0').slice(0, 6)}`
  const hundredths = Number(digits.slice(0, -2))
  return `${writer(0).format(Math.floor(hundredths / 100))}${hundredths % 100 === 0 ? '' : `.${String(hundredths % 100).padStart(2, '0').replace(/0$/, '')}`}%`
}

/** "20270310" → "2027-03-10"; any other text stays as it is. */
export const dateWritten = (expiry: string): string => expiry.replace(/^(\d{4})(\d{2})(\d{2})$/, '$1-$2-$3')

/** A word of the engine in plain letters: "vendor_hist" → "vendor hist". */
export const plainWord = (word: string): string => word.toLowerCase().replaceAll('_', ' ')
