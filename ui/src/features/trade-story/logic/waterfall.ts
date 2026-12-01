/**
 * Bar widths for stages that differ by orders of magnitude (microseconds beside minutes). A straight
 * scale would shrink every fast stage to nothing, so widths follow the logarithm of the duration.
 * The text beside each bar always states the real duration.
 */
export function barWidths(durationsMs: readonly number[]): readonly number[] {
  const scaled = durationsMs.map((ms) => Math.log10(Math.max(ms, 0) + 1))
  const top = Math.max(0, ...scaled)
  return scaled.map((x) => (top === 0 ? 0 : Math.max(2, (x / top) * 100)))
}
