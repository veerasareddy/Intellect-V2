// The page of the session player (REQ-UI-046): load a day, or see and drive the one that is
// loaded. It never says that a day is loaded before the topic `player` does.
import type { LoadedSession } from '@/contract/types'
import { etClock } from '@/shared/etTime'
import { KeyValueRow } from '@/shared/KeyValueRow'
import { PageHeader } from '@/shared/PageHeader'
import { Panel } from '@/shared/Panel'
import { usePlayer, type Player } from './context'
import { Controls } from './Controls'
import { LoadForm } from './LoadForm'
import { useSessions } from './useSessions'
import { capitalText, kindText, runsText, sessionName, stateText } from './words'
import styles from './Player.module.css'

function Day({ player, loaded }: { player: Player; loaded: LoadedSession }) {
  return (
    <Panel title="Loaded day">
      <KeyValueRow label="Data">{kindText(loaded.kind)}</KeyValueRow>
      <KeyValueRow label="Day">{sessionName(loaded.session, loaded.date)}</KeyValueRow>
      <KeyValueRow label="Starting capital">{capitalText(loaded.start_capital)}</KeyValueRow>
      <KeyValueRow label="Settings and strategies">{runsText(loaded.runs)}</KeyValueRow>
      <KeyValueRow label="Time of the day">{etClock(loaded.position)}</KeyValueRow>
      <KeyValueRow label="State">{stateText(loaded)}</KeyValueRow>
      {loaded.broker_unwatched && <p className={styles.bad}>Your broker is not watched.</p>}
      <p className={styles.note}>While a day is loaded, your own settings, scanners, strategies and Dry Run stay as they are. To change them, press Leave. Pages that show examples may still accept a change, but it changes nothing of yours.</p>
      <Controls player={player} loaded={loaded} />
      <button type="button" className={styles.button} onClick={() => { player.openDrawer(true) }}>Show the events</button>
    </Panel>
  )
}

function Choose({ player }: { player: Player }) {
  const { sessions, retry } = useSessions(player.engine)
  return (
    <Panel title="Play a day">
      {sessions.kind === 'asking' && <p className={styles.note}>Asking for the days that can be played.</p>}
      {sessions.kind === 'failed' && (
        <>
          <p className={styles.bad} role="alert">{sessions.reason}</p>
          <button type="button" className={styles.button} onClick={retry}>Try again</button>
        </>
      )}
      {sessions.kind === 'list' && <LoadForm player={player} sessions={sessions.sessions} />}
    </Panel>
  )
}

function Body() {
  const player = usePlayer()
  if (player === null) return <p className={styles.note}>The sample day is played by Intellect’s engine, inside the app.</p>
  if (!player.known) {
    // The banner above gives the reason and the way to ask again.
    return <p className={styles.note}>{player.problem === null ? 'Asking whether a day is loaded.' : 'Intellect cannot tell whether a day is loaded.'}</p>
  }
  return player.loaded === null ? <Choose player={player} /> : <Day player={player} loaded={player.loaded} />
}

export function PlayerPage() {
  return (
    <div className={styles.page}>
      <PageHeader title="Sample day" subtitle="Play an invented day to see how Intellect works. Nothing is sent to a broker." />
      <Body />
    </div>
  )
}
