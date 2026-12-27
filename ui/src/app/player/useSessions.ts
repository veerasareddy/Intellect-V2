// The days that can be played, asked once and again on request.
import { useCallback, useEffect, useState } from 'react'
import type { PlayerSession } from '@/contract/types'
import type { PlayerEngine } from '@/data/player'

type Sessions =
  | { readonly kind: 'asking' }
  | { readonly kind: 'failed'; readonly reason: string }
  | { readonly kind: 'list'; readonly sessions: readonly PlayerSession[] }

export function useSessions(engine: PlayerEngine): { sessions: Sessions; retry: () => void } {
  const [sessions, setSessions] = useState<Sessions>({ kind: 'asking' })
  const [turn, setTurn] = useState(0)
  useEffect(() => {
    let alive = true
    void engine.sessions().then((answer) => {
      if (!alive) return
      if (answer.kind === 'answer') setSessions({ kind: 'list', sessions: answer.data.sessions })
      else setSessions({ kind: 'failed', reason: answer.kind === 'refused' ? answer.refusal.message : 'Intellect’s engine did not answer.' })
    })
    return () => { alive = false }
  }, [engine, turn])
  const retry = useCallback(() => {
    setSessions({ kind: 'asking' })
    setTurn((n) => n + 1)
  }, [])
  return { sessions, retry }
}
