// What happens in the card inside the app: the typed passwords, what was sent, and the recovery
// code while it is shown. A password and a code live only here, and no longer than they are shown.
import { useCallback, useEffect, useRef, useState, type SyntheticEvent } from 'react'
import type { SignedIn } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import type { OwnerEngine } from '@/data/owner'
import { useRefusal } from './useRefusal'

const WELCOME_MS = 520

type Phase =
  | { readonly name: 'entering' }
  | { readonly name: 'sending' }
  | { readonly name: 'code'; readonly code: string; readonly sending: boolean }
  /** With a `code` where the code card was up: it stays until the pages open. */
  | { readonly name: 'welcome'; readonly code?: string }

interface Entry {
  readonly password: string
  readonly again: string
  readonly shown: boolean
  readonly error: string
  readonly shake: boolean
  readonly wait: number
  readonly phase: Phase
  readonly setPassword: (value: string) => void
  readonly setAgain: (value: string) => void
  readonly toggleShown: () => void
  /** Empties the fields, for when they leave the screen. */
  readonly forget: () => void
  /** Makes the owner on a first run, else signs in. */
  readonly submit: (first: boolean) => (event: SyntheticEvent) => void
  readonly confirm: (event: SyntheticEvent) => void
  readonly later: () => void
}

/** The two fields and whether they can be read. */
function useFields() {
  const [password, setPassword] = useState('')
  const [again, setAgain] = useState('')
  const [shown, setShown] = useState(false)
  const forget = useCallback(() => {
    setPassword('')
    setAgain('')
    setShown(false)
  }, [])
  return { password, again, shown, setPassword, setAgain, setShown, forget }
}

export function useEntry(args: { engine: OwnerEngine; onSignedIn: () => void; onRefused: () => void }): Entry {
  const { engine, onSignedIn, onRefused } = args
  const { password, again, shown, setPassword, setAgain, setShown, forget } = useFields()
  const { error, shake, wait, refused, typed } = useRefusal()
  const [phase, setPhase] = useState<Phase>({ name: 'entering' })
  // Whether a command is on its way. The phase alone lags behind a second press in the same moment,
  // and a password sent twice would count twice.
  const busy = useRef(false)

  useEffect(() => {
    if (phase.name !== 'welcome') return
    const id = setTimeout(onSignedIn, WELCOME_MS)
    return () => { clearTimeout(id) }
  }, [phase.name, onSignedIn])

  const answered = (answer: Answer<SignedIn>): void => {
    busy.current = false
    forget()
    if (answer.kind !== 'answer') {
      refused(answer)
      onRefused()
      setPhase({ name: 'entering' })
      return
    }
    const code = answer.data.recovery_code
    setPhase(code === undefined ? { name: 'welcome' } : { name: 'code', code, sending: false })
  }

  const submit = (first: boolean) => (event: SyntheticEvent): void => {
    event.preventDefault()
    if (busy.current || phase.name !== 'entering' || wait > 0 || password === '' || (first && again === '')) return
    busy.current = true
    setPhase({ name: 'sending' })
    typed()
    void (first ? engine.create(password, again) : engine.login(password)).then(answered)
  }

  const confirm = (event: SyntheticEvent): void => {
    event.preventDefault()
    if (busy.current || phase.name !== 'code') return
    busy.current = true
    const { code } = phase
    setPhase({ name: 'code', code, sending: true })
    typed()
    void engine.confirmCode(code).then((answer) => {
      busy.current = false
      if (answer.kind === 'answer') { setPhase({ name: 'welcome', code }); return }
      refused(answer)
      // Without a session the code on the screen can never count.
      const over = answer.kind === 'refused' && answer.refusal.reason_code === 'NOT_LOGGED_IN'
      setPhase(over ? { name: 'entering' } : { name: 'code', code, sending: false })
    })
  }

  return {
    password, again, shown, error, shake, wait, phase, forget, submit, confirm,
    setPassword: (value) => { setPassword(value); typed() },
    setAgain: (value) => { setAgain(value); typed() },
    toggleShown: () => { setShown((s) => !s) },
    later: () => {
      if (phase.name !== 'code') return
      typed()
      setPhase({ name: 'welcome', code: phase.code })
    },
  }
}
