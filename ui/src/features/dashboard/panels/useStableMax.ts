import { useEffect, useState } from 'react'
import { HOLD_MS, stabilise, type StableValue } from '../logic/stability'

/** `current`, but falling only after it has stayed lower for a few seconds, so the number does not jitter. */
export function useStableMax(current: number): number {
  const [stable, setStable] = useState<StableValue>(() => ({ value: current, since: Date.now() }))

  useEffect(() => {
    setStable((previous) => stabilise(previous, current, Date.now()))
  }, [current])

  useEffect(() => {
    if (stable.value <= current) return
    const id = setTimeout(() => { setStable((previous) => stabilise(previous, current, Date.now())) }, HOLD_MS + 1)
    return () => { clearTimeout(id) }
  }, [stable.value, current])

  return Math.max(stable.value, current)
}
