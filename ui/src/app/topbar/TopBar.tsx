// The one row of every page (REQ-UI-003, 004): what the engine is in, and the controls.
import { Icon } from '@/shared/Icon'
import { etClock } from '@/shared/etTime'
import { useNow } from '@/shared/useNow'
import type { Commands } from './useCommands'
import type { EngineState } from './useEngineState'
import { autoChip, environmentPill, routeBadge, type Label } from './words'
import styles from './TopBar.module.css'

interface TopBarProps {
  /** False in a browser, where there is no engine. */
  readonly hasEngine: boolean
  readonly state: EngineState
  readonly commands: Commands
  /** Why no control that needs the engine can be used; null where one can. */
  readonly hold: string | null
  readonly username: string
  readonly signOut: () => void
  readonly onShutdown: () => void
}

function Chip({ label, title }: { label: Label; title?: string }) {
  return <span className={styles.chip} data-tone={label.tone} title={title}>{label.text}</span>
}

function linkChip(hasEngine: boolean, lost: number | null): Label {
  if (!hasEngine) return { text: 'NO ENGINE IN A BROWSER', tone: 'offline' }
  return lost === null ? { text: 'ENGINE ONLINE', tone: 'neutral' } : { text: 'ENGINE LINK LOST', tone: 'offline' }
}

/** Nothing in NORMAL. */
function safetyChip(state: EngineState): Label | null {
  if (state.safety === null) return { text: 'SAFETY UNKNOWN', tone: 'warn' }
  if (state.safety.state === 'NORMAL') return null
  return { text: state.safety.state, tone: state.safety.state === 'HALTED' ? 'live' : 'warn' }
}

function Status({ hasEngine, state }: Pick<TopBarProps, 'hasEngine' | 'state'>) {
  const { mode } = state
  const safety = safetyChip(state)
  return (
    <>
      <span className={styles.brand}>INTELLECT</span>
      <Chip label={environmentPill(mode)} />
      {mode === null ? null : <Chip label={autoChip(mode)} title="Dry Run simulates automated entries only." />}
      {mode === null ? null : <Chip label={routeBadge(mode)} title="Where your manual orders go." />}
      <Chip label={linkChip(hasEngine, state.lost)} />
      {safety === null ? null : <Chip label={safety} />}
    </>
  )
}

function KillSwitch({ state, commands, hold }: Pick<TopBarProps, 'state' | 'commands' | 'hold'>) {
  const engaged = state.mode?.kill_switch
  const text = engaged === undefined ? 'Kill switch' : engaged ? 'Release kill switch' : 'Engage kill switch'
  return (
    <button type="button" className={styles.kill} data-on={engaged === true} disabled={hold !== null || commands.busy} title={hold ?? undefined}
      onClick={engaged ? commands.release : commands.engage}>{text}</button>
  )
}

function DryRun({ state, commands, hold }: Pick<TopBarProps, 'state' | 'commands' | 'hold'>) {
  const { mode } = state
  const on = mode?.dry_run[mode.environment] ?? false
  return (
    <button type="button" className={styles.dry} disabled={hold !== null || commands.busy} title={hold ?? undefined}
      onClick={() => { if (mode) commands.dryRun(mode.environment, !on) }}>{on ? 'Turn Dry Run off' : 'Turn Dry Run on'}</button>
  )
}

function Session({ commands, hold, state, username, signOut, onShutdown }: TopBarProps) {
  const off = hold !== null || commands.busy
  return (
    <>
      <button type="button" className={styles.restart} aria-label="Restart system" disabled={off} title={hold ?? 'Restart system'}
        onClick={() => { void commands.end('restart', null) }}><Icon name="refresh" size={13} strokeWidth={2.5} /></button>
      <button type="button" className={styles.shutdown} aria-label="Shutdown system" disabled={off} title={hold ?? 'Shutdown system'}
        onClick={onShutdown}><Icon name="power" size={13} strokeWidth={2.5} /></button>
      <span className={styles.divider} />
      <span className={styles.avatar}>{username.charAt(0).toUpperCase()}</span>
      <span className={styles.name}>{username}</span>
      <button type="button" className={styles.signOut} title="Sign out" aria-label="Sign out" disabled={state.lost !== null} onClick={signOut}>
        <Icon name="logout" size={11} strokeWidth={2.2} />
      </button>
    </>
  )
}

export function TopBar(props: TopBarProps) {
  const now = useNow()
  return (
    <section className={styles.bar} aria-label="Top bar">
      <Status hasEngine={props.hasEngine} state={props.state} />
      <span className={styles.space} />
      <DryRun {...props} />
      <KillSwitch {...props} />
      <span className={styles.clock}>{etClock(now.toISOString())}</span>
      <Session {...props} />
    </section>
  )
}
