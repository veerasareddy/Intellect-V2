import { useMemo } from 'react'
import type { StudiesEngine } from '@/data/studies'
import { Stale } from '@/shared/Stale'
import { viewOf } from '@/shared/study/engineStudy'
import { TradeStudyDialog } from '@/shared/study/TradeStudyDialog'
import { fitted } from '@/shared/useAsked'
import { useAskedOnChange } from '@/shared/useAskedOnChange'
import { usePageActive } from '@/shared/usePageActive'
import styles from '../parts/TradeLog.module.css'

/** One closed trade's study from the engine, asked again when the engine says a trade changed. */
export function TradeStudy({ engine, tradeId, changes, onClose }: { readonly engine: StudiesEngine; readonly tradeId: string; readonly changes: number; readonly onClose: () => void }) {
  const ask = useMemo(() => async () => fitted(await engine.study(tradeId), (d) => d.trade.trade_id === tradeId), [engine, tradeId])
  const asked = useAskedOnChange(ask, changes, usePageActive())
  const view = useMemo(() => (asked.data === null ? null : viewOf(asked.data)), [asked.data])
  const problem = asked.problem === null ? null : `This trade’s study could not be loaded. ${asked.problem}`
  const old = <Stale asked={asked} everyMs={Number.POSITIVE_INFINITY} className={styles.old} />
  return <TradeStudyDialog tradeId={tradeId} study={view} problem={problem} onClose={onClose} old={old} />
}
