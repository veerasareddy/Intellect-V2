import styles from './TradeRef.module.css'
/** The trade's identifier, gold and monospaced, the same everywhere on the page. */
export function TradeRef({ id, large = false }: { id: string; large?: boolean }) {
  return <span className={styles.ref} data-large={large}>#{id}</span>
}
