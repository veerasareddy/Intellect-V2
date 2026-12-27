import { useEffect, useMemo, useRef, useState } from 'react'
import { studiesEngine, type StudiesEngine } from '@/data/studies'
import { Stale } from '@/shared/Stale'
import { TradeStudyDialog } from '@/shared/study/TradeStudyDialog'
import { fitted } from '@/shared/useAsked'
import { useAskedOnChange } from '@/shared/useAskedOnChange'
import { usePageActive } from '@/shared/usePageActive'
import { UNTIL_CHANGE, useNews } from '../news'
import { viewOf } from '@/shared/study/engineStudy'
import styles from './StudyButton.module.css'

function Study({ engine, tradeId, onClose }: { readonly engine: StudiesEngine; readonly tradeId: string; readonly onClose: () => void }) {
  const ask = useMemo(() => async () => fitted(await engine.study(tradeId), (d) => d.trade.trade_id === tradeId), [engine, tradeId])
  const asked = useAskedOnChange(ask, useNews().trades, usePageActive())
  const view = useMemo(() => (asked.data === null ? null : viewOf(asked.data)), [asked.data])
  const problem = asked.problem === null ? null : `This trade’s study could not be loaded. ${asked.problem}`
  const old = <Stale asked={asked} everyMs={UNTIL_CHANGE} className={styles.old} />
  return <TradeStudyDialog tradeId={tradeId} study={view} problem={problem} onClose={onClose} old={old} />
}

/** Opens the study of one trade. There is none in a browser. */
export function StudyButton({ tradeId }: { readonly tradeId: string }) {
  const [engine] = useState(() => studiesEngine())
  const [open, setOpen] = useState(false)
  const button = useRef<HTMLButtonElement>(null)
  const opened = useRef(false)
  // The dialog leaves the page with its study, so the keyboard is brought back to where it was.
  useEffect(() => {
    if (!open && opened.current) button.current?.focus()
    opened.current = open
  }, [open])
  if (engine === null) return null
  return (
    <>
      <button ref={button} type="button" className={styles.button} onClick={() => { setOpen(true) }}>Study the charts</button>
      {open ? <Study engine={engine} tradeId={tradeId} onClose={() => { setOpen(false) }} /> : null}
    </>
  )
}
