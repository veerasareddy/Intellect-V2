// Whether the card asks for the recovery code instead of the password, and what it says once the password is changed.
import { useCallback, useState } from 'react'
import type { OwnerEngine } from '@/data/owner'
import { useRecovery } from './useRecovery'
export function useWayBack(engine: OwnerEngine, onRefused: () => void) {
  const [recovering, setRecovering] = useState(false)
  const [recovered, setRecovered] = useState(false)
  const onDone = useCallback(() => { setRecovered(true); setRecovering(false) }, [])
  const recovery = useRecovery({ engine, onDone, onRefused })
  return {
    recovery, recovering, recovered,
    forgot: () => { setRecovered(false); setRecovering(true) },
    back: () => { setRecovering(false) },
  }
}
