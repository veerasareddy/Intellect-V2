import { useState } from 'react'
import type { OpenSpread } from '@/data/spreads'
import { PriceControl } from '../orders/PriceControl'
import { stepPrice, toMicro } from '../logic/price'
import styles from './CloseControls.module.css'
interface Props { readonly s: OpenSpread; readonly busy: boolean; readonly problem: string | null; readonly onCloseNow: () => void; readonly onCloseAt: (net: string) => void }
/**
 * The two ways to close, on the card: Close now (at the current net price, after one confirmation), or Close at a price you choose, which
 * waits in Working orders until the market reaches it. You can change or cancel that order there, and the spread reopens if you cancel it.
 */
export function CloseControls({ s, busy, problem, onCloseNow, onCloseAt }: Props) {
  const [text, setText] = useState(() => stepPrice(String(s.current_net), s.tick, 0, s.current_net))
  const open = s.state === 'OPEN'
  return (
    <div className={styles.box}>
      <h4 className={styles.title}>Close</h4>
      <PriceControl label="Close at a price" text={text} tick={s.tick} mid={s.current_net} natural={s.close_natural_net} currency={s.currency} onText={setText} />
      {problem ? <p className={styles.problem} role="alert">{problem}</p> : null}
      <div className={styles.actions}>
        <button type="button" className={styles.at} disabled={!open || busy || toMicro(text) === null} onClick={() => { onCloseAt(text.trim()) }}>Send close order</button>
        <button type="button" className={styles.now} disabled={!open || busy} onClick={onCloseNow}>Close now</button>
      </div>
      {open ? null : <p className={styles.closing}>A close order is working. Change its price or cancel it in Working orders.</p>}
    </div>
  )
}
