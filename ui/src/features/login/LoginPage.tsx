// The sign-in of the prototype in a plain browser, on the mock. Inside the app `EngineLogin` stands
// here instead.
import { useEffect, useRef, useState } from 'react'
import { fetchAppVersion } from '@/data/auth'
import type { Session } from '@/data/session'
import { EnvironmentPicker } from './EnvironmentPicker'
import { BOOT_MS, LoginFrame } from './LoginFrame'
import { Notice } from './Notice'
import { PasswordField } from './PasswordField'
import { ReconnectNotice } from './ReconnectNotice'
import { SubmitButton } from './SubmitButton'
import { TransitionNotice } from './TransitionNotice'
import { useLoginForm } from './useLoginForm'
import { suggestedEnvironment, twsHeading, twsIsOffline, useServerProbe } from './useServerProbe'
import { formatVersionLabel } from './version'
import styles from './LoginPage.module.css'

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
  const passwordRef = useRef<HTMLInputElement>(null)

  useEffect(() => {
    const id = setTimeout(() => { passwordRef.current?.focus() }, BOOT_MS)
    return () => { clearTimeout(id) }
  }, [])

  const locked = form.submitting || form.welcome
  return (
    <LoginFrame lede="Authenticate to access the trading terminal" shake={form.shake} leaving={form.welcome} versionLabel={versionLabel}>
      <form className={styles.form} onSubmit={form.submit} autoComplete="off">
        <PasswordField id="password" label="Password" placeholder="Enter password" autoComplete="current-password" inputRef={passwordRef}
          value={form.password} shown={form.showPassword} disabled={locked} toggleDisabled={form.submitting}
          onChange={form.setPassword} onToggle={form.toggleShowPassword} />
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
    </LoginFrame>
  )
}
