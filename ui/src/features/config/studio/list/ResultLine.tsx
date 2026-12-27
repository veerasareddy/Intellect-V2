import { useEffect, useRef } from 'react'
import styles from '../Studio.module.css'
import type { Result } from './logic/store'

interface Props {
  readonly result: Result | undefined
  readonly waiting?: boolean
  /** The name of the definition, where the line does not stand at it. */
  readonly name?: string | undefined
  readonly onClose: () => void
}

/** What the last press came to, where it was pressed. A refusal stays until it is closed. */
export function ResultLine({ result, waiting = false, name, onClose }: Props) {
  const line = useRef<HTMLParagraphElement>(null)
  const before = useRef(result)
  // A refusal that comes in under the last row would end below the window.
  useEffect(() => {
    if (result !== before.current && result?.ok === false) line.current?.scrollIntoView({ block: 'nearest' })
    before.current = result
  }, [result])
  if (waiting) return <p className={`${styles.note} ${styles.under}`} role="status">Waiting for Intellect…</p>
  if (result === undefined) return null
  return (
    <p ref={line} className={`${styles.result} ${styles.under}`} data-ok={result.ok} role={result.ok ? 'status' : 'alert'}>
      {name === undefined ? result.text : `${name}: ${result.text}`}
      {result.ok ? null : <button type="button" className={styles.close} aria-label="Close this message" onClick={onClose}>✕</button>}
    </p>
  )
}
