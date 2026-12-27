// Play, pause and step. While the figures are old, or a command is on its way, none is offered.
import type { LoadedSession } from '@/contract/types'
import { useCommandLock } from '@/shared/locks'
import type { Player } from './context'
import styles from './Player.module.css'

/** `inDrawer`: the drawer covers the banner, so it has to be closed first. */
export function Controls({ player, loaded, inDrawer = false }: { player: Player; loaded: LoadedSession; inDrawer?: boolean }) {
  const off = player.busy || !player.current
  const lock = useCommandLock()
  if (loaded.over) {
    const how = inDrawer ? 'Close this panel, then press Leave' : 'Press Leave on the banner'
    return <div className={styles.controls}><p className={styles.note}>The day is over. {how} to go back to your own data.</p></div>
  }
  return (
    <div className={styles.controls}>
      <div className={styles.buttons} role="group" aria-label="Play controls">
        <button type="button" className={styles.button} {...lock(off || loaded.playing)} onClick={player.play}>Play</button>
        <button type="button" className={styles.button} {...lock(off || !loaded.playing)} onClick={player.pause}>Pause</button>
        <button type="button" className={styles.button} {...lock(off || loaded.playing)}onClick={player.step}>Step</button>
      </div>
      {loaded.playing && <p className={styles.note}>Pause to step.</p>}
    </div>
  )
}
