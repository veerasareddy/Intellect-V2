import { useCallback, useEffect, useState } from 'react'
import type { SystemStatus } from '@/contract/types'
import type { OwnerEngine } from '@/data/owner'

/** A locked page has no topic, so it asks again while it is shown (19 §4). */
const ASK_AGAIN_MS = 5000

type EngineState =
  | { readonly kind: 'asking' }
  | { readonly kind: 'status'; readonly status: SystemStatus }
  /** `words` are the engine's own where it refused; empty where nothing came back. */
  | { readonly kind: 'silent'; readonly words: string }

export function useEngineStatus(engine: OwnerEngine): { readonly state: EngineState; readonly askNow: () => void } {
  const [state, setState] = useState<EngineState>({ kind: 'asking' })
  const [asked, setAsked] = useState(0)

  useEffect(() => {
    let alive = true
    let next: ReturnType<typeof setTimeout> | undefined
    const ask = async (): Promise<void> => {
      const answer = await engine.status()
      if (!alive) return
      if (answer.kind === 'answer') setState({ kind: 'status', status: answer.data })
      else setState({ kind: 'silent', words: answer.kind === 'refused' ? answer.refusal.message : '' })
      next = setTimeout(() => { void ask() }, ASK_AGAIN_MS)
    }
    void ask()
    return () => {
      alive = false
      clearTimeout(next)
    }
  }, [engine, asked])

  return { state, askNow: useCallback(() => { setAsked((n) => n + 1) }, []) }
}
