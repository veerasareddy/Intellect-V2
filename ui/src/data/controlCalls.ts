// The commands and the topics of 19 that the top bar needs, as the bridge carries them.
import type { Accepted, Mode, Safety, SafetyResume, SetDryRun, SetKillSwitch, StopRequest, SystemState } from '@/contract/types'

export const CONTROL_CALLS = {
  'mode.set_kill_switch': 'mode_set_kill_switch',
  'mode.set_dry_run': 'mode_set_dry_run',
  'safety.resume': 'safety_resume',
  'system.shutdown': 'system_shutdown',
  'system.restart': 'system_restart',
} as const

export interface ControlCommands {
  'mode.set_kill_switch': { body: SetKillSwitch; answer: Accepted }
  'mode.set_dry_run': { body: SetDryRun; answer: Accepted }
  'safety.resume': { body: SafetyResume; answer: Accepted }
  'system.shutdown': { body: StopRequest; answer: Accepted }
  'system.restart': { body: StopRequest; answer: Accepted }
}

export interface Held {
  totals: { real: { positions: number; working_orders: number }; dry_run: { positions: number; working_orders: number } }
  unassigned: { exec_key: string }[]
}
export interface Planned {
  platform_mode: SystemState['platform_mode']
  stop: { restarts: boolean } | null
}

export interface ControlTopics {
  mode: { snapshot: Mode; delta: Mode }
  safety: { snapshot: Safety; delta: Safety }
  /** Of `Positions` and `PositionsChanged` only the counts, which is all that is read yet. */
  positions: { snapshot: Held; delta: Held }
  /** Of `SystemState` only the planned stop. */
  system: { snapshot: Planned; delta: Planned }
}
