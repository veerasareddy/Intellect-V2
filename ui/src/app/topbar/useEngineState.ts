// What the top bar knows of the engine: its topics and whether it still speaks. A copy that is not
// current counts as unknown, so the state of an engine that has ended never looks current.
import { useEffect, useState, useSyncExternalStore } from 'react'
import type { Mode, Safety } from '@/contract/types'
import type { ControlEngine, Open, Planned } from '@/data/controls'
import { SILENT_MS } from '@/data/link'
import type { TopicCopy } from '@/data/topics'

const never = () => () => undefined
const NOTHING = { data: null, current: false, problem: null } as const
const nothing = () => NOTHING
const NOTHING_OPEN: Open = { positions: 0, orders: 0, unmatched: 0 }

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

/**
 * The stop that runs, as the engine said it last. It ends when the engine says so ("Keep running",
 * a stop that failed, a new start) and at no guess of the page, so silence changes nothing.
 */
function useStopping(planned: { readonly data: Planned | null; readonly current: boolean }) {
  const [said, setSaid] = useState<'restart' | 'shutdown' | null>(null)
  if (planned.current && planned.data !== null) {
    const { platform_mode, stop } = planned.data
    const now = platform_mode !== 'SHUTTING_DOWN' ? null : stop?.restarts ? 'restart' : 'shutdown'
    if (now !== said) setSaid(now)
  }
  return said
}

export function useEngineState(engine: ControlEngine | null) {
  const mode = useCopy(engine?.mode)
  const safety = useCopy(engine?.safety)
  const open = useCopy(engine?.open)
  const stopping = useStopping(useCopy(engine?.system))
  const lost = useLostLink(engine)
  const known = <T>(copy: { readonly data: T | null; readonly current: boolean }): T | null =>
    (lost === null && copy.current ? copy.data : null)
  return {
    mode: known<Mode>(mode),
    safety: known<Safety>(safety),
    /** What is open at the engine; null while that is not known. */
    open: engine === null ? NOTHING_OPEN : known<Open>(open),
    stopping,
    problem: lost === null ? (mode.problem ?? safety.problem ?? open.problem) : null,
    lost,
    retry: () => { engine?.mode.retry(); engine?.safety.retry(); engine?.open.retry(); engine?.system.retry() },
  }
}

export type EngineState = ReturnType<typeof useEngineState>
