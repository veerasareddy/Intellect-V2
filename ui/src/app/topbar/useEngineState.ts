// What the top bar knows of the engine: its two topics and whether it still speaks. A copy that is
// not current counts as unknown, so the state of an engine that has ended never looks current.
import { useEffect, useState, useSyncExternalStore } from 'react'
import type { Mode, Safety } from '@/contract/types'
import type { ControlEngine } from '@/data/controls'
import { SILENT_MS } from '@/data/link'
import type { TopicCopy } from '@/data/topics'

const never = () => () => undefined
const NOTHING = { data: null, current: false, problem: null } as const
const nothing = () => NOTHING

/** Seconds since the engine was last heard, or null while the link holds. */
function useLostLink(engine: ControlEngine | null): number | null {
  const [since, setSince] = useState<number | null>(null)
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    if (engine === null) return
    const look = () => {
      const at = Date.now()
      setNow(at)
      // The link counts as lost only after that long without a word.
      setSince((before) => (engine.linkStale() ? (before ?? at - SILENT_MS) : null))
    }
    const timer = setInterval(look, 1000)
    return () => { clearInterval(timer) }
  }, [engine])
  return since === null ? null : Math.floor((now - since) / 1000)
}

function useCopy<T>(copy: TopicCopy<T> | undefined) {
  return useSyncExternalStore(copy?.subscribe ?? never, copy?.get ?? nothing)
}

export function useEngineState(engine: ControlEngine | null) {
  const mode = useCopy(engine?.mode)
  const safety = useCopy(engine?.safety)
  const exposed = useCopy(engine?.exposed)
  const lost = useLostLink(engine)
  const known = <T>(copy: { readonly data: T | null; readonly current: boolean }): T | null =>
    (lost === null && copy.current ? copy.data : null)
  return {
    mode: known<Mode>(mode),
    safety: known<Safety>(safety),
    // Unknown counts as open: only a current, empty list takes the warning away.
    exposed: engine !== null && known<readonly string[]>(exposed)?.length !== 0,
    problem: lost === null ? (mode.problem ?? safety.problem ?? exposed.problem) : null,
    lost,
    retry: () => { engine?.mode.retry(); engine?.safety.retry(); engine?.exposed.retry() },
  }
}

export type EngineState = ReturnType<typeof useEngineState>
