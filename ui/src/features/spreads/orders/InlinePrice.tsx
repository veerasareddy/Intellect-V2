import { stepPrice, toMicro } from '../logic/price'
import styles from './InlinePrice.module.css'
interface Props { readonly label: string; readonly text: string; readonly tick: number; readonly fallback: number; readonly onText: (text: string) => void }
/** A net price on one line: down a tick, the price itself (type it), up a tick. It only keeps the text readable; the engine checks the price. */
export function InlinePrice({ label, text, tick, fallback, onText }: Props) {
  const step = (n: number): void => { onText(stepPrice(text, tick, n, fallback)) }
  return (
    <span className={styles.line}>
      <button type="button" className={styles.step} aria-label="Lower the price by one tick" onClick={() => { step(-1) }}>−</button>
      <input className={styles.input} inputMode="decimal" aria-label={label} aria-invalid={toMicro(text) === null} value={text} onChange={(e) => { onText(e.target.value) }} />
      <button type="button" className={styles.step} aria-label="Raise the price by one tick" onClick={() => { step(1) }}>+</button>
    </span>
  )
}
