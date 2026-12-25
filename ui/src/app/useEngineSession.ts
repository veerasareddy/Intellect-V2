// Whether the engine's session is open, as far as the page has heard. The engine holds it; the web
// view stores no token and no secret (21 §5), so a reload starts at the sign-in card.
import { useQueryClient } from '@tanstack/react-query'
import { useCallback, useEffect, useState } from 'react'
import { onLocked } from '@/data/bridge'
import type { OwnerEngine } from '@/data/owner'
import { forgetKeep } from '@/features/config/useKeep'

const NOT_SIGNED_OUT = 'Sign out did not reach the engine. Quit Intellect to make sure it is locked.'

interface EngineSession {
  readonly signedIn: boolean
  /** Why the sign-in card is shown again; null where the person asked for it. */
  readonly notice: string | null
  readonly open: () => void
  readonly signOut: () => void
}

export function useEngineSession(engine: OwnerEngine): EngineSession {
  const [signedIn, setSignedIn] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const queries = useQueryClient()

  // A sign-in starts from nothing: what was read in the last session is read anew, and a topic is
  // subscribed anew, since the engine ended its subscription with the session.
  const close = useCallback((why: string | null) => {
    forgetKeep()
    queries.clear()
    setNotice(why)
    setSignedIn(false)
    window.history.replaceState(null, '', '/login')
  }, [queries])

  useEffect(() => (signedIn ? onLocked(close) : undefined), [signedIn, close])

  const open = useCallback(() => {
    setNotice(null)
    setSignedIn(true)
    window.history.replaceState(null, '', '/#dashboard')
  }, [])

  const signOut = useCallback(() => {
    void engine.logout().then((answer) => {
      const locked = answer.kind === 'answer' || (answer.kind === 'refused' && answer.refusal.reason_code === 'NOT_LOGGED_IN')
      close(locked ? null : NOT_SIGNED_OUT)
    })
  }, [engine, close])

  return { signedIn, notice, open, signOut }
}
