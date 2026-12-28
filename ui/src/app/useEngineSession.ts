// Whether the engine's session is open, as far as the page has heard. The engine holds it; the web
// view stores no token and no secret (21 §5), so a reload starts at the sign-in card.
import { useQueryClient } from '@tanstack/react-query'
import { useCallback, useEffect, useState } from 'react'
import { onLocked } from '@/data/bridge'
import type { OwnerEngine } from '@/data/owner'
import { forgetStudio } from '@/features/config/studio/list/useStudio'
import { forgetConfig } from '@/features/config/useConfig'

/** A sign-out that is not confirmed is sent again after this long. */
const TELL_AGAIN_MS = 5000

/** A sign-out on its way, or one that the engine has not confirmed and is asked about again. */
type Leaving ='asking' | 'unconfirmed' | null

/** Sends the sign-out until the engine confirms it, or says itself that it is locked. */
function tell(engine: OwnerEngine, told: (leaving: Leaving) => void): void {
  void engine.logout().then((answer) => {
    if (answer.kind === 'answer' || (answer.kind === 'refused' && answer.refusal.reason_code === 'NOT_LOGGED_IN')) {
      told(null)
      return
    }
    told('unconfirmed')
    setTimeout(() => { tell(engine, told) }, TELL_AGAIN_MS)
  })
}

interface EngineSession {
  readonly signedIn: boolean
  readonly leaving: Leaving
  /** Why the sign-in card is shown again; null where the person asked for it. */
  readonly notice: string | null
  readonly open: () => void
  readonly signOut: () => void
}

export function useEngineSession(engine: OwnerEngine): EngineSession {
  const [signedIn, setSignedIn] = useState(false)
  const [leaving, setLeaving] = useState<Leaving>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const queries = useQueryClient()

  // A sign-in starts from nothing: what was read in the last session is read anew, and a topic is
  // subscribed anew, since the engine ended its subscription with the session.
  const close = useCallback((why: string | null) => {
    forgetConfig()
    forgetStudio()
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

  // The pages go at the press, whatever the engine then does. The engine is told in the same
  // moment and first, so that it is locked before anything else is asked of it.
  const signOut = useCallback(() => {
    setLeaving('asking')
    tell(engine, setLeaving)
    close(null)
  }, [engine, close])

  return { signedIn, leaving, notice, open, signOut }
}
