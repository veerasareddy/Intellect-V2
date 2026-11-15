// Black–Scholes for synthetic chains (mock only). Greeks are display values (05 §2).
function cdf(x: number): number {
  // Abramowitz–Stegun 7.1.26
  const t = 1 / (1 + 0.3275911 * Math.abs(x) / Math.SQRT2)
  const y = 1 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * Math.exp(-(x * x) / 2)
  return x >= 0 ? (1 + y) / 2 : (1 - y) / 2
}
const pdf = (x: number) => Math.exp(-(x * x) / 2) / Math.sqrt(2 * Math.PI)

export interface Greeks { price: number; delta: number; gamma: number; theta: number; vega: number }

export function blackScholes(spot: number, strike: number, years: number, vol: number, right: 'C' | 'P', r = 0.04): Greeks {
  const T = Math.max(years, 1 / (365 * 24 * 60)) // floor at one minute
  const sq = Math.sqrt(T)
  const d1 = (Math.log(spot / strike) + (r + (vol * vol) / 2) * T) / (vol * sq)
  const d2 = d1 - vol * sq
  const disc = Math.exp(-r * T)
  const price = right === 'C' ? spot * cdf(d1) - strike * disc * cdf(d2) : strike * disc * cdf(-d2) - spot * cdf(-d1)
  const delta = right === 'C' ? cdf(d1) : cdf(d1) - 1
  const gamma = pdf(d1) / (spot * vol * sq)
  const vega = (spot * pdf(d1) * sq) / 100
  const theta = (-(spot * pdf(d1) * vol) / (2 * sq) - (right === 'C' ? 1 : -1) * r * strike * disc * cdf(right === 'C' ? d2 : -d2)) / 365
  return { price: Math.max(price, 0), delta, gamma, theta, vega }
}
