// The question of a LOAD or a LEAVE, in the words of the player.
import { StopDialog } from '@/shared/StopDialog'
import type { Commands } from './useCommands'
import { simulatedOnly } from './words'

const WORDS = {
  LOAD: { title: 'Before the day is loaded: check what is open', goOn: 'Close Intellect and load the day' },
  LEAVE: { title: 'Before you leave the day: check what is open', goOn: 'Close Intellect and leave the day' },
} as const

/** Only a loaded day is left, so only LEAVE is spoken of as a played day here. */
export function StopQuestion({ question, busy, goOn, stay }: Pick<Commands, 'busy' | 'goOn' | 'stay' | 'question'>) {
  if (question === null) return null
  const { title, goOn: label } = WORDS[question.of]
  const played = question.of === 'LEAVE' && (question.list === null || simulatedOnly(question.list))
  return (
    <StopDialog title={title} message={question.message} list={question.list} played={played} changed={question.changed} busy={busy}
      goOn={label} stay="Do not close" onGoOn={goOn} onStay={stay} />
  )
}
