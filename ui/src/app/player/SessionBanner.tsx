// The banner of a loaded day, on every page with "Leave" (33 §5, point 4), and the word of a day
// that was not loaded. It stands outside the page, so it stays when a page breaks.
import type { LoadedSession, Refusal } from '@/contract/types'
import { etClock } from '@/shared/etTime'
import { useCommandLock } from '@/shared/locks'
import { usePlayer, type Player } from './context'
import { EventsDrawer } from './EventsDrawer'
import { CommandNotes, keepKeys, Notes } from './Notes'
import { kindText, sessionName, stateText } from './words'
import styles from './Player.module.css'

const UNKNOWN = 'Intellect cannot tell whether a sample day is being played.'
/** Every page that reads the played day from the engine, and what of it does (33 §5): the next one is one more word. */
const SHOWS_THE_DAY = ['Options', 'Trade Story', 'Portfolio', 'Analytics', 'the chart and the chain on Manual']
const EXAMPLES = `Only ${new Intl.ListFormat('en-US').format(SHOWS_THE_DAY)} show this day. Other trading figures are examples.`

function Loaded({ player, loaded }: { player: Player; loaded: LoadedSession }) {
  const lock = useCommandLock()
  return (
    <div className={styles.banner} role="region" aria-label="Loaded day" onKeyDown={keepKeys}>
      <p className={styles.line}>
        <strong className={styles.kind}>{kindText(loaded.kind)}</strong> {sessionName(loaded.session, loaded.date)} · {etClock(loaded.position)} · {stateText(loaded)}
        {loaded.broker_unwatched && <strong className={styles.unwatched}> Your broker is not watched.</strong>}
      </p>
      <div className={styles.buttons}>
        <button type="button" className={styles.button} onClick={() => { player.openDrawer(true) }}>Play and events</button>
        <a className={styles.link} href="#player">Sample day page</a>
        <button type="button" className={styles.leave} {...lock(player.busy)}onClick={player.leave}>Leave</button>
      </div>
      <p className={styles.note}>{EXAMPLES}{loaded.kind === 'SYNTHETIC' && ' The day is invented, so its results are no evidence.'}</p>
      {!player.drawer && <Notes player={player} />}
    </div>
  )
}

/** A LOAD is on its way out of this app: said over whichever page is open. */
function Restarting({ player }: { player: Player }) {
  return (
    <div className={styles.banner} onKeyDown={keepKeys}>
      <CommandNotes restarting={player.restarting} stuck={player.stuck} refused={null} />
    </div>
  )
}

function NotLoaded({ why }: { why: Refusal }) {
  return (
    <div className={styles.banner} role="alert" onKeyDown={keepKeys}>
      <p className={styles.line}><strong>The day was not loaded.</strong> {why.message}</p>
      <div className={styles.buttons}>
        <a className={styles.link} href="#player">Open the sample day page to try again</a>
      </div>
    </div>
  )
}

function Lost({ player }: { player: Player }) {
  return (
    <div className={styles.banner} role="alert" onKeyDown={keepKeys}>
      <p className={styles.line}>{UNKNOWN} {player.problem}</p>
      <div className={styles.buttons}>
        <button type="button" className={styles.button} onClick={player.engine.player.retry}>Try again</button>
      </div>
    </div>
  )
}

export function SessionBanner() {
  const player = usePlayer()
  if (player === null) return null
  const { loaded, notLoaded } = player
  if (loaded !== null) {
    return (
      <>
        <Loaded player={player} loaded={loaded} />
        <EventsDrawer player={player} loaded={loaded} />
      </>
    )
  }
  if (player.restarting || player.stuck) return <Restarting player={player} />
  if (notLoaded !== undefined) return <NotLoaded why={notLoaded} />
  return !player.known && player.problem !== null ? <Lost player={player} /> : null
}
