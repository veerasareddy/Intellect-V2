import { useCallback, useState } from 'react'
import { setDryRun, stopSystem } from '@/data/system'

export type Pending = 'go-live' | 'go-live-again' | 'shutdown' | null

export interface Controls {
  readonly pending: Pending
  readonly ask: (what: Exclude<Pending, null>) => void
  readonly confirm: () => void
  readonly cancel: () => void
  readonly enableDryRun: () => void
}

/**
 * The system controls. Turning real orders ON takes two confirmations; turning Dry Run ON (the safe
 * direction) takes none. Shutdown takes one. `refresh` re-reads the snapshot after a change.
 */
export function useControls(refresh: () => Promise<void>): Controls {
  const [pending, setPending] = useState<Pending>(null)

  const change = useCallback((enabled: boolean) => {
    void setDryRun(enabled).then(refresh)
  }, [refresh])

  const confirm = useCallback(() => {
    if (pending === 'go-live') { setPending('go-live-again'); return }
    if (pending === 'go-live-again') change(false)
    if (pending === 'shutdown') void stopSystem()
    setPending(null)
  }, [pending, change])

  return {
    pending,
    ask: setPending,
    confirm,
    cancel: useCallback(() => { setPending(null) }, []),
    enableDryRun: useCallback(() => { change(true) }, [change]),
  }
}
