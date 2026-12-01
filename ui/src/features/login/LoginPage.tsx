import { useEffect, useRef, useState } from 'react'
import { fetchAppVersion } from '@/data/auth'
import { Icon } from '@/shared/Icon'
import type { Session } from '@/data/session'
import { Backdrop } from './Backdrop'
import { Brand } from './Brand'
import { Card } from './Card'
import { EnvironmentPicker } from './EnvironmentPicker'
import { Field } from './Field'
import { Corners, Tagline } from './Footer'
import { MarketPill } from './MarketPill'
import { Notice } from './Notice'
import { ReconnectNotice } from './ReconnectNotice'
import { SubmitButton } from './SubmitButton'
import { TransitionNotice } from './TransitionNotice'
import { useLoginForm } from './useLoginForm'
import { suggestedEnvironment, twsHeading, twsIsOffline, useServerProbe } from './useServerProbe'
import { formatVersionLabel } from './version'
import styles from './LoginPage.module.css'

const BOOT_MS = 120

function useVersionLabel(): string {
  const [label, setLabel] = useState('')
  useEffect(() => {
    let alive = true
    void fetchAppVersion().then((version) => { if (alive) setLabel(formatVersionLabel(version)) })
    return () => { alive = false }
  }, [])
  return label
}

export function LoginPage({ onSignedIn }: { onSignedIn: (session: Session) => void }) {
  const server = useServerProbe()
  const form = useLoginForm({ serverOnline: server.status !== 'offline', suggested: suggestedEnvironment(server), onSignedIn })
  const versionLabel = useVersionLabel()
  const usernameRef = useRef<HTMLInputElement>(null)
  const [booted, setBooted] = useState(false)

  useEffect(() => {
    const id = setTimeout(() => { setBooted(true); usernameRef.current?.focus() }, BOOT_MS)
    return () => { clearTimeout(id) }
  }, [])

  const locked = form.submitting || form.welcome
  return (
    <div className={styles.screen} data-state={form.welcome ? 'leaving' : booted ? 'ready' : 'booting'}>
      <Backdrop />
      <div className={styles.content}>
        <Brand />
        <MarketPill />
        <Card shake={form.shake}>
          <form className={styles.form} onSubmit={form.submit} autoComplete="off">
            <Field id="username" label="Username" icon="user" filled={form.username !== ''}>
              <input id="username" ref={usernameRef} type="text" value={form.username} placeholder="Enter username"
                autoComplete="off" spellCheck={false} disabled={locked}
                onChange={(e) => { form.setUsername(e.target.value) }} />
            </Field>
            <Field id="password" label="Password" icon="lock" filled={form.password !== ''}>
              <input id="password" type={form.showPassword ? 'text' : 'password'} value={form.password}
                placeholder="Enter password" autoComplete="current-password" disabled={locked}
                onChange={(e) => { form.setPassword(e.target.value) }} />
              <button type="button" aria-pressed={form.showPassword} disabled={form.submitting}
                aria-label={form.showPassword ? 'Hide password' : 'Show password'} onClick={form.toggleShowPassword}>
                {form.showPassword ? <EyeOff /> : <EyeOn />}
              </button>
            </Field>
            <EnvironmentPicker selected={form.environment} ports={server.tws} heading={twsHeading(server)}
              disabled={locked} onPick={form.pickEnvironment} />
            {twsIsOffline(server) && (
              <Notice tone="info" icon="info">
                TWS is offline — you can still sign in. Market data via DXFeed. Execution available through Tastytrade/Tradier if configured. IBKR execution resumes when TWS reconnects.
              </Notice>
            )}
            {server.transition.active && <TransitionNotice transition={server.transition} />}
            {server.status === 'offline' && !server.transition.active && <ReconnectNotice attempt={server.attempt} />}
            {form.error !== '' && <Notice tone="error" icon="alert" role="alert">{form.error}</Notice>}
            <SubmitButton disabled={!form.canSubmit} submitting={form.submitting} welcome={form.welcome} serverOffline={server.status === 'offline'} />
          </form>
        </Card>
        <Tagline />
      </div>
      <Corners versionLabel={versionLabel} />
    </div>
  )
}

const EyeOn = () => <Icon name="eye" size={13} strokeWidth={2} />
const EyeOff = () => <Icon name="eye-off" size={13} strokeWidth={2} />
