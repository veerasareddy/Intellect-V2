import styles from './Banner.module.css'

/** Shown while the health feed fails and the last good snapshot stays up. */
export function Banner() {
  return <div className={styles.recovering} role="status">Showing the last good health snapshot while services recover safely.</div>
}
