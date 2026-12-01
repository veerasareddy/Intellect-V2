import { useCallback, useState } from 'react'
import { clearSession, loadSession, saveSession, type Session } from '@/data/session'

interface SessionControl {
  readonly session: Session | null
  readonly signedIn: (session: Session) => void
  readonly signOut: () => void
}

/** Who is signed in. Persists across reloads for 12 hours and sends the URL to a sensible place. */
export function useSession(): SessionControl {
  const [session, setSession] = useState<Session | null>(() => loadSession())

  const signedIn = useCallback((next: Session) => {
    saveSession(next)
    setSession(next)
    window.history.replaceState(null, '', '/#dashboard')
  }, [])

  const signOut = useCallback(() => {
    clearSession()
    setSession(null)
    window.history.replaceState(null, '', '/login')
  }, [])

  return { session, signedIn, signOut }
}
