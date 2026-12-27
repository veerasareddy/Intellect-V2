// The events drawer: the controls, the records of the last step and those that came before. It is
// there only while a day is loaded.
import type { JournalEvent, LoadedSession } from '@/contract/types'
import { EVENTS_KEPT } from '@/data/player'
import { Drawer } from '@/shared/Drawer'
import { etClock, etClockMs } from '@/shared/etTime'
import type { Player } from './context'
import { Controls } from './Controls'
import { Notes } from './Notes'
import { eventDetail, eventTitle, kindText, splitByStep, stateText } from './words'
import styles from './Player.module.css'

function Rows({ events, label }: { events: readonly JournalEvent[]; label: string }) {
  return (
    <ul className={styles.events} aria-label={label}>
      {events.map((event) => (
        <li key={event.event_id} className={styles.event}>
          <span className={styles.when}>{etClockMs(event.at)}</span>
          <span className={styles.what}>{eventTitle(event.event)}</span>
          <span className={styles.detail}>{eventDetail(event)}</span>
        </li>
      ))}
    </ul>
  )
}

const HELD = `The last ${String(EVENTS_KEPT)} events`

/** `reading`: the step is not answered yet, or the records held may lack some of it. */
function ThisStep({ events, moved, reading }: { events: readonly JournalEvent[]; moved: boolean; reading: boolean }) {
  const none = reading ? 'Reading the events…' : 'No record of this step has come.'
  return (
    <section>
      <h3 className={styles.heading}>This step</h3>
      {!moved ? <p className={styles.note}>Waiting for the step.</p>
        : events.length === 0 ? <p className={styles.note}>{none}</p>
          : <Rows events={events} label="Events of this step" />}
    </section>
  )
}

function Stream({ player, loaded }: { player: Player; loaded: LoadedSession }) {
  if (player.eventsProblem !== null) {
    return (
      <>
        <p className={styles.bad} role="alert">The events cannot be shown: {player.eventsProblem}</p>
        <button type="button" className={styles.button} onClick={player.engine.events.retry}>Try again</button>
      </>
    )
  }
  if (player.events === null) return <p className={styles.note}>Asking for the events.</p>
  const { step, earlier } = splitByStep(player.events.events, player.stepFrom, loaded.position)
  return (
    <>
      {!player.eventsCurrent && <p className={styles.bad} role="status">These events may be old.</p>}
      {step !== null && <ThisStep events={step} moved={loaded.position !== player.stepFrom} reading={player.busy || !player.eventsCurrent} />}
      <section>
        <h3 className={styles.heading}>{step === null ? HELD : 'Before this step'}</h3>
        {earlier.length === 0 ? <p className={styles.note}>No events yet.</p> : <Rows events={earlier} label={step === null ? HELD : 'Events before this step'} />}
      </section>
    </>
  )
}

export function EventsDrawer({ player, loaded }: { player: Player; loaded: LoadedSession }) {
  return (
    <Drawer open={player.drawer} title={`Play and events · ${kindText(loaded.kind)}`} onClose={() => { player.openDrawer(false) }}>
      <p className={styles.note}>{etClock(loaded.position)} · {stateText(loaded)}</p>
      <Controls player={player} loaded={loaded} inDrawer />
      <Notes player={player} />
      <Stream player={player} loaded={loaded} />
    </Drawer>
  )
}
