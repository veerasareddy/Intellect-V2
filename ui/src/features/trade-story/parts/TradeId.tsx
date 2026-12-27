import { useEffect, useRef, type RefObject } from 'react'
import { TradeRef } from '@/shared/TradeRef'
import { shortId } from '../logic/shortId'
import styles from './TradeId.module.css'

interface Props {
  readonly id: string
  readonly onOpen: (id: string) => void
  /** The id that is to take the keyboard when its row stands again. */
  readonly wanted?: RefObject<string | null> | undefined
}

/** A trade named in a list by the end of its id: it opens the story, and the whole id is in its title. */
export function TradeId({ id, onOpen, wanted }: Props) {
  const short = shortId(id)
  const button = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    if (wanted?.current !== id) return
    wanted.current = null
    button.current?.focus()
  }, [id, wanted])
  return (
    <button ref={button} type="button" className={styles.open} title={id} aria-label={`Open trade #${short} (${id})`} onClick={() => { onOpen(id) }}>
      <TradeRef id={short} />
    </button>
  )
}
