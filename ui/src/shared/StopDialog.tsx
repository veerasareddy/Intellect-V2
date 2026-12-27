// The question before the app ends with something to check (19 §4): the engine's list and two ways.
// The focus is on the way that changes nothing, also when another list takes the place of one.
import { useEffect, useId, useRef, useState, type KeyboardEvent, type MouseEvent } from 'react'
import type { StopList as List } from '@/contract/types'
import { useCommandLock } from './locks'
import { StopList } from './StopList'
import styles from './StopDialog.module.css'

/** How long the way on is off after a list is shown, so that a press meant for the one before does nothing. */
const READ_MS = 1_000

interface StopDialogProps {
  readonly title: string
  /** The engine's words. */
  readonly message: string
  /** Null where this page cannot read the list: then there is no way on. */
  readonly list: List | null
  /** A played day: everything is simulated, and nothing at the broker is meant. */
  readonly played: boolean
  /** The engine refused the list that was confirmed and sent this one. */
  readonly changed: boolean
  /** The answer is on its way. */
  readonly busy: boolean
  readonly goOn: string
  readonly stay: string
  readonly onGoOn: () => void
  readonly onStay: () => void
}

/**
 * No page key, above all none that sends an order, hears a key pressed here; Escape takes back. A key
 * that is held down presses nothing: it would take the question back and ask it again, over and over.
 */
function keepKeys(event: KeyboardEvent): void {
  if (event.repeat && (event.key === 'Enter' || event.key === ' ')) event.preventDefault()
  if (event.key !== 'Escape') event.stopPropagation()
}

/** The engine's words are about the broker, so a played day has its own. */
function Lead({ played, message, list }: Pick<StopDialogProps, 'played' | 'message' | 'list'>) {
  if (!played) return <p className={styles.note}>{message}</p>
  return (
    <>
      <p className={styles.played}>This is a played day: everything here is simulated, and nothing at your broker is meant.</p>
      {list !== null && <p className={styles.note}>Check the list of what is open, then confirm, or let Intellect run on.</p>}
    </>
  )
}

/** For a list that cannot be read there is no way on from here, but there is a way out. */
function Unreadable({ played }: { played: boolean }) {
  return (
    <>
      <p className={styles.bad}>This page cannot read the list of what is open, so it offers no way on.</p>
      <p className={styles.note}>To close Intellect all the same, end it with your computer’s own means (on a Mac: Apple menu, Force Quit).</p>
      <p className={styles.note}>{played ? 'Nothing real is touched by that: this is a played day.' : 'Then check at your broker what is open. What Intellect itself watches ends with it.'}</p>
    </>
  )
}

/** True once this list has been on screen long enough. */
function useShownLongEnough(list: List | null): boolean {
  const [read, setRead] = useState<List | null>(null)
  useEffect(() => {
    const wait = setTimeout(() => { setRead(list) }, READ_MS)
    return () => { clearTimeout(wait) }
  }, [list])
  return read === list
}

export function StopDialog({ title, message, list, played, changed, busy, goOn, stay, onGoOn, onStay }: StopDialogProps) {
  const ref = useRef<HTMLDialogElement>(null)
  const stayRef = useRef<HTMLButtonElement>(null)
  const titleId = useId()
  const lock = useCommandLock()
  const open = useShownLongEnough(list)
  useEffect(() => {
    const dialog = ref.current
    return () => { dialog?.close() }
  }, [])
  // Another list opens it again, also if the browser has closed it meanwhile.
  useEffect(() => {
    const dialog = ref.current
    if (dialog && !dialog.open) dialog.showModal()
    stayRef.current?.focus()
  }, [list?.token])
  // A second click of a double click would answer a list that nobody has read.
  const go = (event: MouseEvent) => { if (open && event.detail < 2) onGoOn() }

  return (
    <dialog ref={ref} data-stop className={styles.dialog} aria-labelledby={titleId} onKeyDown={keepKeys}
      onCancel={(event) => { event.preventDefault(); onStay() }}
      // A second Escape closes a modal whatever `onCancel` says.
      onClose={(event) => { if (!event.currentTarget.open) onStay() }}>
      <h2 id={titleId} className={styles.title}>{title}</h2>
      <Lead played={played} message={message} list={list} />
      {changed && <p className={styles.bad} role="alert">Something has changed since you saw this list. Check it again.</p>}
      <div className={styles.list} tabIndex={0} role="group" aria-label="What is open">
        {list === null ? <Unreadable played={played} /> : <StopList list={list} played={played} />}
      </div>
      <div className={styles.actions}>
        <button type="button" ref={stayRef} className={styles.stay} disabled={busy} onClick={onStay}>{stay}</button>
        {list !== null && <button type="button" className={styles.go} {...lock(busy)}aria-disabled={!open || undefined} onClick={go}>{goOn}</button>}
      </div>
    </dialog>
  )
}
