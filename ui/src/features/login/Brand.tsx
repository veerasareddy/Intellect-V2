import styles from './Brand.module.css'

export function Brand() {
  return (
    <header className={styles.brand}>
      <div className={styles.bars} aria-hidden="true">
        <span className={`${styles.bar} ${styles.barGreen}`} />
        <span className={`${styles.bar} ${styles.barRed}`} />
      </div>
      <h1 className={styles.wordmark}>INTELLECT</h1>
      <div className={styles.sub}>FINANCE LAB</div>
    </header>
  )
}
