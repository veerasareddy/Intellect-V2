import { ParticleCanvas } from './ParticleCanvas'
import styles from './Backdrop.module.css'

/** Everything behind the login card: particles, grid, glow orbs and the faint wordmark. */
export function Backdrop() {
  return (
    <>
      <ParticleCanvas />
      <div className={styles.grid} />
      <div className={`${styles.orb} ${styles.orbBlue}`} />
      <div className={`${styles.orb} ${styles.orbGreen}`} />
      <div className={`${styles.orb} ${styles.orbGold}`} />
      <div className={styles.watermark} aria-hidden="true">INTELLECT</div>
    </>
  )
}
