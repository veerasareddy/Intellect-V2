// The commands and the topics of 19 that the top bar needs, as the bridge carries them.
import type { Accepted, AnswerStop, Mode, Safety, SafetyResume, SetDryRun, SetKillSwitch, StopList, StopRequest, SystemState } from '@/contract/types'

export const CONTROL_CALLS = {
  'mode.set_kill_switch': 'mode_set_kill_switch',
  'mode.set_dry_run': 'mode_set_dry_run',
  'safety.resume': 'safety_resume',
  'system.shutdown': 'system_shutdown',
  'system.restart': 'system_restart',
  'system.answer_stop': 'system_answer_stop',
} as const

export interface ControlCommands {
  'mode.set_kill_switch': { body: SetKillSwitch; answer: Accepted }
  'mode.set_dry_run': { body: SetDryRun; answer: Accepted }
  'safety.resume': { body: SafetyResume; answer: Accepted }
  'system.shutdown': { body: StopRequest; answer: Accepted }
  'system.restart': { body: StopRequest; answer: Accepted }
  'system.answer_stop': { body: AnswerStop; answer: Accepted }
}

export interface Planned {
  platform_mode: SystemState['platform_mode']
  /** `asked`: the list that the owner is asked about, once the stop has gone on for too long (19 §4). */
  stop: { restarts: boolean; asked: StopList | null } | null
}

export interface ControlTopics {
  mode: { snapshot: Mode; delta: Mode }
  safety: { snapshot: Safety; delta: Safety }
  /** Of `SystemState` only the planned stop. */
  system: { snapshot: Planned; delta: Planned }
}
