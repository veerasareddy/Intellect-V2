import type { HealthSnapshot } from '@/data/health'
import { ConfirmDialog } from '@/shared/ConfirmDialog'
import { Icon } from '@/shared/Icon'
import { useShell } from '@/shared/shell'
import { environmentLabel } from '../logic/format'
import { controlLabels, type ControlLabels } from '../logic/controlLabels'
import type { Controls } from '../useControls'
import styles from './ControlBar.module.css'

interface ControlBarProps {
  readonly system: HealthSnapshot['data']['system']
  readonly restarting: boolean
  readonly onRestart: () => void
  readonly controls: Controls
  readonly simulated: boolean
}

function EnvironmentPill({ system }: { system: ControlBarProps['system'] }) {
  const live = environmentLabel(system.environment) === 'LIVE'
  const mode = live ? (system.dry_run ? 'dry' : 'live') : 'paper'
  return (
    <div className={styles.env} data-mode={mode}>
      <span className={styles.dot} data-pulse={system.running} />
      {live ? (system.dry_run ? 'LIVE · DRY RUN' : 'LIVE') : 'PAPER'}
      <span className={styles.sep} />
      <span className={styles.online} data-on={system.running} />
      <span className={styles.onlineText}>{system.running ? 'Online' : 'Offline'}</span>
    </div>
  )
}

function DryRunSwitch({ dryRun, disabled, controls, labels }: { dryRun: boolean; disabled: boolean; controls: Controls; labels: ControlLabels }) {
  return dryRun ? (
    <>
      <span className={styles.dryOn}>🛡️ DRY RUN ACTIVE</span>
      <button type="button" className={styles.goLive} disabled={disabled} title={labels.goLiveTitle} onClick={() => { controls.ask('go-live') }}>🔴 {labels.goLive}</button>
    </>
  ) : (
    <>
      <span className={styles.liveOn}>{labels.liveBadge}</span>
      <button type="button" className={styles.enableDry} disabled={disabled} title="Enable dry run" onClick={controls.enableDryRun}>🛡️ Enable Dry Run</button>
    </>
  )
}

function UserStrip() {
  const { username, signOut } = useShell()
  if (!username) return null
  return (
    <>
      <span className={styles.divider} />
      <span className={styles.avatar}>{username.charAt(0).toUpperCase()}</span>
      <span className={styles.name}>{username}</span>
      <button type="button" className={styles.signOut} title="Sign out" aria-label="Sign out" onClick={signOut}><Icon name="logout" size={11} strokeWidth={2.2} /></button>
    </>
  )
}

const SHUTDOWN = { title: 'Shutdown the system?', message: 'All services will stop.', confirm: 'Shut down' }

function dialogFor(pending: Controls['pending'], labels: ControlLabels): { title: string; message: string; confirm: string } {
  if (pending === 'go-live-again') return labels.step2
  return pending === 'shutdown' ? SHUTDOWN : labels.step1
}

export function ControlBar({ system, restarting, onRestart, controls, simulated }: ControlBarProps) {
  const labels = controlLabels(simulated)
  const dialog = dialogFor(controls.pending, labels)
  return (
    <div className={styles.bar}>
      <EnvironmentPill system={system} />
      <DryRunSwitch dryRun={system.dry_run} disabled={restarting} controls={controls} labels={labels} />
      <button type="button" className={styles.restart} disabled={restarting} title={restarting ? 'Restarting…' : 'Restart System'} aria-label="Restart system" onClick={onRestart}>
        {restarting ? '⏳' : <Icon name="refresh" size={13} strokeWidth={2.5} />}
      </button>
      <button type="button" className={styles.shutdown} title="Shutdown System" aria-label="Shutdown system" onClick={() => { controls.ask('shutdown') }}>
        <Icon name="power" size={13} strokeWidth={2.5} />
      </button>
      <UserStrip />
      <ConfirmDialog open={controls.pending !== null} title={dialog.title} message={dialog.message} confirmLabel={dialog.confirm}
        danger={controls.pending !== 'go-live'} onConfirm={controls.confirm} onCancel={controls.cancel} />
    </div>
  )
}
