// The question after a stop has gone on for too long, or has met something that the owner had not
// confirmed (08 T-FSM-319, 19 §4): "Quit anyway" with the token of the list that is shown, or "Keep
// running". The engine's list comes with the topic `system` and changes with it; an empty list says that
// everything has finished.
import { useState, useSyncExternalStore } from 'react'
import { simulatedOnly } from '@/app/player/words'
import type { Answer } from '@/data/bridge'
import type { ControlEngine } from '@/data/controls'
import { STOP_NEEDS_CONFIRMATION } from '@/data/stop'
import { StopDialog } from '@/shared/StopDialog'
import type { Accepted, StopList } from '@/contract/types'
type Engine = Pick<ControlEngine, 'system' | 'quitAnyway' | 'keepRunning'>
const UNANSWERED = 'Intellect’s engine did not answer. Look at the list again before you press.'
const TITLE = 'Intellect has not finished closing: check what is open'
const WAITS = 'Intellect waits for your word. "Quit anyway" ends the app now. "Keep running" ends the stop, and Intellect goes on working.'
const FINISHED = 'Everything has finished. Intellect waits for your word to close.'
/** What the engine said to the last answer, when it was no acceptance. */
interface Said {
  readonly text: string
  /** The list that was confirmed is not the one that stands now. */
  readonly changed: boolean
}
function saidOf(answer: Answer<Accepted>): Said | null {
  if (answer.kind === 'answer') return null
  if (answer.kind === 'bridge_error') return { text: UNANSWERED, changed: false }
  const { reason_code, message } = answer.refusal
  return { text: `${message} (${reason_code})`, changed: reason_code === STOP_NEEDS_CONFIRMATION }
}
/** Says that all has finished only for a list that is empty and known. */
const wordsOf = (list: StopList): string =>
  (list.positions.length === 0 && list.orders.length === 0 && list.state_known ? FINISHED : WAITS)
export function StopAnswer({ engine }: { engine: Engine }) {
  const held = useSyncExternalStore(engine.system.subscribe, engine.system.get)
  const [busy, setBusy] = useState(false)
  const [said, setSaid] = useState<Said | null>(null)
  const asked = held.current ? (held.data?.stop?.asked ?? null) : null
  if (asked === null) return null
  const answer = async (send: () => Promise<Answer<Accepted>>): Promise<void> => {
    setBusy(true)
    setSaid(saidOf(await send()))
    setBusy(false)
  }
  const nothing = asked.positions.length === 0 && asked.orders.length === 0
  return (
    <StopDialog title={TITLE} message={said?.text ?? wordsOf(asked)} list={asked} played={!nothing && simulatedOnly(asked)} changed={said?.changed === true}
      busy={busy} goOn="Quit anyway" stay="Keep running"
      onGoOn={() => { void answer(() => engine.quitAnyway(asked.token)) }} onStay={() => { void answer(() => engine.keepRunning()) }} />
  )
}
