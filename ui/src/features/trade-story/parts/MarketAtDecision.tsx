import type { DecisionDetail } from '@/contract/types'
import { currencyIn } from '../logic/values'
import { marketChips } from '../story/market'
import { Chips } from './Chips'
import styles from './Waiting.module.css'

const why = ({ outcome, market }: DecisionDetail): string | null => {
  if (market !== null) return null
  return outcome === 'APPROVED'
    ? 'No record holds the market at this decision.'
    : 'No record holds the market at this decision: it ended before an order was proposed.'
}

/** The market as it was when the decision was taken. `null`: the engine decided nothing here. */
export function MarketAtDecision({ decision }: { readonly decision: DecisionDetail | null }) {
  const note = decision === null ? 'This trade was not decided by the engine, so no market was recorded for it.' : why(decision)
  return (
    <>
      {note === null ? null : <p className={styles.note}>{note}</p>}
      <Chips chips={marketChips(decision?.market ?? null, currencyIn(decision?.gates.flatMap((g) => Object.values(g.values)) ?? []))} />
    </>
  )
}
