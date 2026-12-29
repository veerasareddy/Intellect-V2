import { useEffect, useState, type ReactNode } from 'react'
import type { SystemVersion } from '@/contract/types'
import { askStart, checkEngine, quitWithoutEngine, type EngineCheck, type StartStep } from '@/data/system'
import { StartScreen } from './StartScreen'

/** While the data is not ready, the next question follows this long after an answer. */
const ASK_AGAIN_MS = 500

/** A match is no state of its own: the start line stays until the start has been asked about. */
type Seen = Exclude<EngineCheck, { kind: 'match' }> | StartStep

/** The app once the engine's data is ready; until then, or otherwise, only the start screen. */
export function GateView({ result, onQuit, children }: { result: Seen | null; onQuit?: (() => void) | undefined; children: ReactNode }) {
  if (result?.kind === 'ready') return children
  return <StartScreen check={result} onQuit={onQuit} />
}

/** Compares the versions once, then asks how far the start is, one question at a time. */
function useStart(pending: Promise<EngineCheck> | null, ask: () => Promise<StartStep>): Seen | null {
  const [seen, setSeen] = useState<Seen | null>(null)
  useEffect(() => {
    let alive = true
    let next: ReturnType<typeof setTimeout> | undefined
    const follow = async (engine: SystemVersion): Promise<void> => {
      const step = await ask()
      if (!alive) return
      setSeen(step.kind === 'unanswered' ? { ...step, engine } : step)
      if (step.kind === 'waiting') next = setTimeout(() => { void follow(engine) }, ASK_AGAIN_MS)
    }
    void pending?.then((check) => {
      if (!alive) return
      if (check.kind === 'match') void follow(check.engine)
      else setSeen(check)
    })
    return () => {
      alive = false
      clearTimeout(next)
    }
  }, [pending, ask])
  return seen
}

interface EngineGateProps {
  /** Null when there is nothing to check (a browser). It must give the same promise every time. */
  readonly check?: () => Promise<EngineCheck> | null
  /** It must be the same function at every render. */
  readonly ask?: () => Promise<StartStep>
  /** Quit where no engine runs. */
  readonly quit?: () => Promise<void>
  readonly children: ReactNode
}

export function EngineGate({ check = checkEngine, ask = askStart, quit = quitWithoutEngine, children }: EngineGateProps) {
  const [pending] = useState(check)
  const seen = useStart(pending, ask)
  return pending ? <GateView result={seen} onQuit={() => { void quit() }}>{children}</GateView> : children
}
