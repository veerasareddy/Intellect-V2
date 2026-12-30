// A Quit that comes while the app is locked asks for the password first, and nothing has stopped until
// then (21 §5). While no owner exists the engine ends the app without a question (19 §4), so the
// first thing is to ask it: it refuses with NOT_LOGGED_IN where an owner has to sign in.
import { useEffect } from 'react'
import type { ControlEngine } from '@/data/controls'
import type { ShellQuit } from './shellQuit'
import styles from './Stop.module.css'
const NOT_LOGGED_IN = 'NOT_LOGGED_IN'
export function LockedQuit({ quit, engine }: { quit: ShellQuit; engine: Pick<ControlEngine, 'shutdown'> | null }) {
  const { asked, done } = quit
  useEffect(() => {
    if (!asked || engine === null) return
    let alive = true
    void engine.shutdown(null).then((answer) => {
      // Anything but the lock has an answer of its own, which the page shows once the owner has signed in.
      if (alive && !(answer.kind === 'refused' && answer.refusal.reason_code === NOT_LOGGED_IN)) done()
    })
    return () => { alive = false }
  }, [asked, engine, done])
  if (!asked) return null
  return <p className={styles.waits} role="status">Intellect closes after you have signed in and checked what is open.</p>
}
