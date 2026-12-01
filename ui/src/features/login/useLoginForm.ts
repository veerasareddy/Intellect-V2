import { useEffect, useState, type SyntheticEvent } from 'react'
import { signIn, type Credentials } from '@/data/auth'
import type { ApiFailure } from '@/data/http'
import type { Environment } from '@/data/environment'
import type { Session } from '@/data/session'

const SHAKE_MS = 500
const WELCOME_MS = 520

type Phase = { readonly name: 'editing' } | { readonly name: 'submitting' } | { readonly name: 'welcome'; readonly session: Session }

export function failureMessage(failure: ApiFailure): string {
  if (failure.kind === 'network') return 'Cannot reach server. Check the application is running.'
  if (failure.kind === 'invalid') return 'The server sent a reply this version does not understand.'
  return failure.message.trim() === '' ? 'Invalid username or password' : failure.message
}

interface LoginForm {
  readonly username: string
  readonly password: string
  readonly environment: Environment
  readonly showPassword: boolean
  readonly error: string
  readonly shake: boolean
  readonly submitting: boolean
  readonly welcome: boolean
  readonly canSubmit: boolean
  readonly setUsername: (value: string) => void
  readonly setPassword: (value: string) => void
  readonly pickEnvironment: (value: Environment) => void
  readonly toggleShowPassword: () => void
  readonly submit: (event: SyntheticEvent) => void
}

/** Form state and submission. `serverOnline` gates sign-in; `suggested` is the preselected environment. */
export function useLoginForm(args: {
  serverOnline: boolean
  suggested: Environment | null
  onSignedIn: (session: Session) => void
}): LoginForm {
  const { serverOnline, suggested, onSignedIn } = args
  const [username, setUsernameRaw] = useState('')
  const [password, setPasswordRaw] = useState('')
  const [picked, setPicked] = useState<Environment | null>(null)
  const [showPassword, setShowPassword] = useState(false)
  const [error, setError] = useState('')
  const [shake, setShake] = useState(false)
  const [phase, setPhase] = useState<Phase>({ name: 'editing' })

  useEffect(() => {
    if (!shake) return
    const id = setTimeout(() => { setShake(false) }, SHAKE_MS)
    return () => { clearTimeout(id) }
  }, [shake])

  useEffect(() => {
    if (phase.name !== 'welcome') return
    const id = setTimeout(() => { onSignedIn(phase.session) }, WELCOME_MS)
    return () => { clearTimeout(id) }
  }, [phase, onSignedIn])

  const environment = picked ?? suggested ?? 'paper'
  const ready = username.trim() !== '' && password !== ''
  const idle = phase.name === 'editing'

  const submit = (event: SyntheticEvent): void => {
    event.preventDefault()
    if (!ready || !idle || !serverOnline) return
    setPhase({ name: 'submitting' })
    setError('')
    const credentials: Credentials = { username: username.trim(), password, environment }
    void signIn(credentials).then((result) => {
      if (result.ok) { setPhase({ name: 'welcome', session: result.data }); return }
      setError(failureMessage(result.failure))
      setShake(true)
      setPhase({ name: 'editing' })
    })
  }

  return {
    username, password, environment, showPassword, error, shake,
    submitting: phase.name === 'submitting',
    welcome: phase.name === 'welcome',
    canSubmit: ready && idle && serverOnline,
    setUsername: (value) => { setUsernameRaw(value); setError('') },
    setPassword: (value) => { setPasswordRaw(value); setError('') },
    pickEnvironment: setPicked,
    toggleShowPassword: () => { setShowPassword((s) => !s) },
    submit,
  }
}
