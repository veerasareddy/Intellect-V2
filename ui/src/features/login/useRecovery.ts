// The way back in with the recovery code (21 §5): the code and a new password, typed twice. They live only
// here, and no longer than the engine takes to answer.
import { useRef, useState, type SyntheticEvent } from 'react'
import type { OwnerEngine } from '@/data/owner'
import { useRefusal } from './useRefusal'
interface Recovery {
  readonly code: string
  readonly password: string
  readonly again: string
  readonly shown: boolean
  readonly sending: boolean
  readonly error: string
  readonly shake: boolean
  /** Seconds until the engine takes another entry. */
  readonly wait: number
  readonly setCode: (value: string) => void
  readonly setPassword: (value: string) => void
  readonly setAgain: (value: string) => void
  readonly toggleShown: () => void
  readonly submit: (event: SyntheticEvent) => void
}
/** `onDone`: the engine has set the new password. It opened no session, so the page goes back to the sign-in. */
export function useRecovery(args: { engine: OwnerEngine; onDone: () => void; onRefused: () => void }): Recovery {
  const { engine, onDone, onRefused } = args
  const [code, setCode] = useState('')
  const [password, setPassword] = useState('')
  const [again, setAgain] = useState('')
  const [shown, setShown] = useState(false)
  const [sending, setSending] = useState(false)
  const { error, shake, wait, refused, typed } = useRefusal()
  // Whether a command is on its way. `sending` alone lags behind a second press in the same moment, and a code
  // sent twice would count twice.
  const busy = useRef(false)
  const submit = (event: SyntheticEvent): void => {
    event.preventDefault()
    if (busy.current || wait > 0 || code === '' || password === '' || again === '') return
    busy.current = true
    setSending(true)
    typed()
    void engine.recover(code, password, again).then((answer) => {
      busy.current = false
      setCode('')
      setPassword('')
      setAgain('')
      setShown(false)
      setSending(false)
      if (answer.kind === 'answer') { onDone(); return }
      refused(answer)
      onRefused()
    })
  }
  const typing = (set: (value: string) => void) => (value: string): void => { set(value); typed() }
  return {
    code, password, again, shown, sending, error, shake, wait, submit,
    setCode: typing(setCode), setPassword: typing(setPassword), setAgain: typing(setAgain),
    toggleShown: () => { setShown((s) => !s) },
  }
}
