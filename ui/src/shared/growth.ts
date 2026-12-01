// Geometry of a growth curve. Pure, so the shape is tested without a browser.
interface Geometry {
  readonly line: string
  readonly area: string
  readonly last: { readonly x: number; readonly y: number }
  /** Height of the starting balance as a dashed reference line. */
  readonly baseline: number
}
/** Points for a polyline across `width` x `height`; the first value is the starting balance. */
export function growthGeometry(values: readonly number[], width: number, height: number, pad: number): Geometry | null {
  if (values.length < 2) return null
  const min = Math.min(...values)
  const range = Math.max(...values) - min || 1
  const x = (i: number): number => pad + (i / (values.length - 1)) * (width - pad * 2)
  const y = (v: number): number => height - pad - ((v - min) / range) * (height - pad * 2)
  const line = values.map((v, i) => `${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(' ')
  const lastIndex = values.length - 1
  return {
    line,
    area: `${String(pad)},${String(height)} ${line} ${x(lastIndex).toFixed(1)},${String(height)}`,
    last: { x: x(lastIndex), y: y(values[lastIndex] ?? 0) },
    baseline: y(values[0] ?? 0),
  }
}
