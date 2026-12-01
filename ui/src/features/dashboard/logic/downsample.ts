// Largest-Triangle-Three-Buckets downsampling: keeps the visual shape of a long series in few points.
export interface Series {
  readonly values: readonly number[]
  readonly labels: readonly string[]
}

const at = (xs: readonly number[], i: number): number => xs[i] ?? 0

interface Bucket {
  readonly from: number
  readonly to: number
  readonly prev: number
  readonly avgX: number
  readonly avgY: number
}

/** The point in the bucket that forms the largest triangle with the previous pick and the next bucket's average. */
function bestInBucket(values: readonly number[], { from, to, prev, avgX, avgY }: Bucket): number {
  const prevY = at(values, prev)
  let best = from
  let bestArea = -1
  for (let j = from; j < to; j++) {
    const area = Math.abs((prev - avgX) * (at(values, j) - prevY) - (prev - j) * (avgY - prevY))
    if (area > bestArea) { bestArea = area; best = j }
  }
  return best
}

function nextBucketAverage(values: readonly number[], start: number, end: number): [number, number] {
  if (end <= start) return [start, at(values, start)]
  let x = 0
  let y = 0
  for (let j = start; j < end; j++) { x += j; y += at(values, j) }
  return [x / (end - start), y / (end - start)]
}

export function downsample(series: Series, maxPoints: number): Series {
  const n = series.values.length
  if (n <= maxPoints || maxPoints < 3) return series
  const size = (n - 2) / (maxPoints - 2)
  const picked = [0]
  for (let i = 1; i < maxPoints - 1; i++) {
    const from = Math.floor((i - 1) * size) + 1
    const to = Math.min(Math.floor(i * size) + 1, n - 1)
    const nextEnd = Math.min(Math.floor((i + 1) * size) + 1, n - 1)
    const [avgX, avgY] = nextBucketAverage(series.values, Math.floor(i * size) + 1, nextEnd)
    picked.push(bestInBucket(series.values, { from, to, prev: picked[picked.length - 1] ?? 0, avgX, avgY }))
  }
  picked.push(n - 1)
  return { values: picked.map((i) => at(series.values, i)), labels: picked.map((i) => series.labels[i] ?? '') }
}
