// The banner of a loaded day on the locked page, also before the first sign-in: "Leave" needs no
// password (33 §5, point 4). No topic is served while locked, so `system.status` says which day.
import { useEffect, useState } from 'react'
import type { PlayedSession } from '@/contract/types'
import type { OwnerEngine } from '@/data/owner'
import type { PlayerEngine } from '@/data/player'
import { CommandNotes, keepKeys } from './Notes'
import { StopQuestion } from './StopQuestion'
import { useCommands } from './useCommands'
import { kindText, sessionName } from './words'
import styles from './Player.module.css'

export const ASK_AGAIN_MS = 3000

/** The session the engine says is loaded; asked until it answers. A change of it is a Restart. */
function useLoadedSession(owner: Pick<OwnerEngine, 'status'>): PlayedSession | null {
  const [session, setSession] = useState<PlayedSession | null>(null)
  useEffect(() => {
    let alive = true
    let next: ReturnType<typeof setTimeout> | undefined
    const ask = async (): Promise<void> => {
      const answer = await owner.status()
      if (!alive) return
      if (answer.kind === 'answer') setSession(answer.data.session ?? null)
      else next = setTimeout(() => { void ask() }, ASK_AGAIN_MS)
    }
    void ask()
    return () => {
      alive = false
      clearTimeout(next)
    }
  }, [owner])
  return session
}

interface LockedBannerProps {
  readonly owner: Pick<OwnerEngine, 'status'>
  readonly player: Pick<PlayerEngine, 'leave'>
}

export function LockedBanner({ owner, player }: LockedBannerProps) {
  const session = useLoadedSession(owner)
  const commands = useCommands()
  const { busy, restarting, stuck, refused, send } = commands
  if (session === null) return null
  return (
    <>
      <div className={`${styles.banner} ${styles.locked}`} role="region" aria-label="Loaded day" onKeyDown={keepKeys}>
        <p className={styles.line}>
          <strong className={styles.kind}>{kindText(session.kind)}</strong> {sessionName(session.session)} is loaded. Leave ends it and needs no password. Then sign in as always.
        </p>
        <div className={styles.buttons}>
          <button type="button" className={styles.leave} disabled={busy} onClick={() => { void send((token) => player.leave(token), 'LEAVE') }}>Leave</button>
        </div>
        <CommandNotes restarting={restarting} stuck={stuck} refused={refused} />
      </div>
      <StopQuestion {...commands} />
    </>
  )
}
