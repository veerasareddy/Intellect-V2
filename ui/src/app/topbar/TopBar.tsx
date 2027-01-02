// The one row of every page (REQ-UI-003, 004): what the engine is in, and the controls.
import type { ReactNode } from 'react'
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
  /** Why Dry Run cannot be changed; null where it can. */
  readonly dryHold: string | null
  /** The same for Restart and Shutdown. */
  readonly stopHold: string | null
  /** The same for the kill switch, which waits for nothing but the link. */
  readonly killHold: string | null
  readonly username: string
  readonly signOut: () => void
  readonly onShutdown: () => void
  /** The alert bell with its count; none in a browser. */
  readonly bell?: ReactNode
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
  return { text: state.safety.state, tone: state.safety.state === 'HALTED' ? 'halted' : 'warn' }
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

function KillSwitch({ hasEngine, state, commands, killHold }: Pick<TopBarProps, 'hasEngine' | 'state' | 'commands' | 'killHold'>) {
  const engaged = state.mode?.kill_switch
  // Where the engine has not said, engaging is what can be asked: it only reduces.
  const text = engaged ? 'Release kill switch' : hasEngine ? 'Engage kill switch' : 'Kill switch'
  return (
    <button type="button" className={styles.kill} data-on={engaged === true} disabled={killHold !== null} title={killHold ?? undefined}
      onClick={engaged ? commands.release : commands.engage}>{text}</button>
  )
}

/** Why a control that waits its turn is off; null where it can be used. */
const offWhy = (hold: string | null, commands: Commands): string | null =>
  hold ?? (commands.waiting === null ? null : `Waiting for the engine’s answer to ${commands.waiting}.`)

function DryRun(props: Pick<TopBarProps, 'state' | 'commands' | 'dryHold'>) {
  const { mode } = props.state
  const on = mode?.dry_run[mode.environment] ?? false
  const why = offWhy(props.dryHold, props.commands)
  const text = mode === null ? 'Dry Run unknown' : on ? 'Turn Dry Run off' : 'Turn Dry Run on'
  return (
    <button type="button" className={styles.dry} disabled={why !== null} title={why ?? undefined}
      onClick={() => { if (mode) props.commands.dryRun(mode.environment, !on) }}>{text}</button>
  )
}

function Session(props: TopBarProps) {
  const { commands, state, username, signOut, onShutdown } = props
  const why = offWhy(props.stopHold, commands)
  const lost = state.lost !== null
  return (
    <>
      <button type="button" className={styles.restart} aria-label="Restart system" disabled={why !== null} title={why ?? 'Restart system'}
        onClick={() => { void commands.end('restart', null) }}><Icon name="refresh" size={13} strokeWidth={2.5} /></button>
      <button type="button" className={styles.shutdown} aria-label="Shutdown system" disabled={why !== null} title={why ?? 'Shutdown system'}
        onClick={onShutdown}><Icon name="power" size={13} strokeWidth={2.5} /></button>
      <span className={styles.divider} />
      <span className={styles.avatar}>{username.charAt(0).toUpperCase()}</span>
      <span className={styles.name}>{username}</span>
      <button type="button" className={styles.signOut} aria-label="Sign out" disabled={lost} title={lost ? (props.killHold ?? undefined) : 'Sign out'} onClick={signOut}>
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
      {props.bell}
      <span className={styles.clock}>{etClock(now.toISOString())}</span>
      <Session {...props} />
    </section>
  )
}
