import { isBullish, optionSide } from './tone'
import styles from './DirectionChip.module.css'
/** ▲ green for bullish, ▼ red for bearish. `option` reads CALL or PUT, `bias` reads BULLISH or BEARISH. */
export function DirectionChip({ direction, words }: { direction: string; words: 'option' | 'bias' }) {
  const bullish = isBullish(direction)
  const text = words === 'option' ? optionSide(direction) : bullish ? 'BULLISH' : 'BEARISH'
  return <span className={styles.chip} data-bullish={bullish}>{bullish ? '▲' : '▼'} {text}</span>
}
