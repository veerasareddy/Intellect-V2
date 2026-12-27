import { useEffect, useRef } from 'react'
import { StudyButton } from '../study/StudyButton'
import { StorySections } from './StorySections'
import styles from './TradeDetail.module.css'
/** One trade: the hero, the journey, the timing and every step. The record comes from the trade's own story. */
export function TradeDetail({ tradeId, onBack, to = 'Story' }: { readonly tradeId: string; readonly onBack: () => void; readonly to?: string }) {
  const back = useRef<HTMLButtonElement>(null)
  // What opened the trade has left the page: the keyboard goes on from the top of the story.
  useEffect(() => { back.current?.focus() }, [tradeId])
  return (
    <div>
      <button ref={back} type="button" className={styles.back} onClick={onBack}>← Back to {to}</button>
      <StudyButton tradeId={tradeId} />
      <StorySections tradeId={tradeId} />
    </div>
  )
}
