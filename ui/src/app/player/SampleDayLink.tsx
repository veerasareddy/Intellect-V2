// "Try a sample day" (28 §4 F1a): offered in the app while the engine says that no day is loaded.
import { usePlayer } from './context'
import styles from './Player.module.css'

export function SampleDayLink() {
  const player = usePlayer()
  if (player === null || !player.known || player.loaded !== null) return null
  return <p className={styles.offer}><a className={styles.link} href="#player">Try a sample day</a></p>
}
