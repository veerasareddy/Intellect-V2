// Geometry of the wealth curve: the plan's total at the end of each stage against the book actually reached.
// Pure, so the shape is tested without a browser. Linear scale: the curve is honest about how steep the plan is.
interface Stage { readonly week: number; readonly phase: string; readonly total: number; readonly actualEnd: number | null }
interface Band { readonly phase: string; readonly index: number; readonly x: number; readonly width: number }
interface Curve {
  readonly plan: string
  readonly area: string
  readonly actual: string
  readonly bands: readonly Band[]
  readonly marker: { readonly x: number; readonly y: number } | null
}
/** Plan and actual lines across `width` x `height`; the actual line stops at the last stage reached. */
export function wealthCurve(stages: readonly Stage[], currentWeek: number, width: number, height: number, pad: number): Curve | null {
  if (stages.length < 2) return null
  const top = Math.max(...stages.map((s) => Math.max(s.total, s.actualEnd ?? 0))) || 1
  const step = (width - pad * 2) / (stages.length - 1)
  const x = (i: number): number => pad + i * step
  const y = (v: number): number => height - pad - (v / top) * (height - pad * 2)
  const plan = stages.map((s, i) => `${x(i).toFixed(1)},${y(s.total).toFixed(1)}`).join(' ')
  const reached = stages.flatMap((s, i) => (s.actualEnd === null || s.week > currentWeek ? [] : [`${x(i).toFixed(1)},${y(s.actualEnd).toFixed(1)}`]))
  const names = [...new Set(stages.map((s) => s.phase))]
  const bands = names.map((phase, index) => {
    const at = stages.flatMap((s, i) => (s.phase === phase ? [i] : []))
    const first = at[0] ?? 0, last = at[at.length - 1] ?? first
    return { phase, index, x: x(first) - step / 2, width: (last - first + 1) * step }
  })
  const at = stages.findIndex((s) => s.week === currentWeek)
  const here = stages[at]
  return {
    plan, area: `${String(pad)},${String(height - pad)} ${plan} ${x(stages.length - 1).toFixed(1)},${String(height - pad)}`, actual: reached.join(' '), bands,
    marker: here ? { x: x(at), y: y(here.actualEnd ?? here.total) } : null,
  }
}
