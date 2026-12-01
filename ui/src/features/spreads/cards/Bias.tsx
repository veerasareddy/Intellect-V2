import { biasText } from '../logic/format'
import styles from './Bias.module.css'
const ARROW: Readonly<Record<string, string>> = { BULLISH: '▲', BEARISH: '▼', NEUTRAL: '◆' }
/** Which way a spread leans, in words as well as colour. A straddle or a condor is neutral, not up or down. */
export function Bias({ bias }: { bias: string }) {
  return <span className={styles.bias} data-bias={bias}>{ARROW[bias] ?? '◆'} {biasText(bias)}</span>
}
