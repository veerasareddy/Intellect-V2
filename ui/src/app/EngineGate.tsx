import { useEffect, useState, type ReactNode } from 'react'
import { checkEngine, type EngineCheck } from '@/data/system'
import { StartScreen } from './StartScreen'

/** The app when the engine's contract matches; until then, or otherwise, only the start screen. */
export function GateView({ result, children }: { result: EngineCheck | null; children: ReactNode }) {
  if (result?.kind === 'match') return children
  return <StartScreen check={result} />
}

interface EngineGateProps {
  /** Null when there is nothing to check (a browser). It must give the same promise every time. */
  readonly check?: () => Promise<EngineCheck> | null
  readonly children: ReactNode
}

export function EngineGate({ check = checkEngine, children }: EngineGateProps) {
  const [pending] = useState(check)
  const [result, setResult] = useState<EngineCheck | null>(null)
  useEffect(() => { void pending?.then(setResult) }, [pending])
  return pending ? <GateView result={result}>{children}</GateView> : children
}
