import { useShell } from './shell'
import { TradeRef } from './TradeRef'
import styles from './TradeLink.module.css'
/** A trade's reference that opens its full story. Anywhere a trade is named, it is named with this. */
export function TradeLink({ id }: { id: string }) {
  const { go } = useShell()
  return (
    <button type="button" className={styles.link} title={`Open the story of trade ${id}`} aria-label={`Open the story of trade ${id}`}
      onClick={() => { go('trade-center', { tab: 'story', trade: id }) }}>
      <TradeRef id={id} />
    </button>
  )
}
