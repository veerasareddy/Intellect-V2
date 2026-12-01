import { useEffect, useRef, useState } from 'react'
import styles from './FlashPrice.module.css'
const FLASH_MS = 300
/**
 * A price that updates in place. Only prices the owner is watching (the contract in the ticket, and contracts held or with working
 * orders) also flash their text when they move; every other price just changes its number, so a chain of eighty quotes feels live
 * without blinking. Nothing is added or removed: only an attribute and the text change.
 */
export function FlashPrice({ value, kind, watch, inline = false }: { value: number; kind: 'bid' | 'ask'; watch: boolean; inline?: boolean }) {
  const before = useRef(value)
  const [flash, setFlash] = useState<'up' | 'down' | null>(null)
  useEffect(() => {
    if (value === before.current) return
    const up = value > before.current
    before.current = value
    if (!watch) return
    setFlash(up ? 'up' : 'down')
    const timer = setTimeout(() => { setFlash(null) }, FLASH_MS)
    return () => { clearTimeout(timer) }
  }, [value, watch])
  return <span className={styles.price} data-kind={kind} data-inline={inline} data-flash={flash ?? undefined}>{value.toFixed(2)}</span>
}
