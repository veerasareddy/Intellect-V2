import styles from './SyntheticMark.module.css'

/** The mark beside every price and figure of the invented sample day (33 §5). */
export function SyntheticMark() {
  return <span className={styles.mark} role="note" title="An invented sample day. None of these prices and figures is real.">SYNTHETIC</span>
}
