// What every place of the player says about its commands and about the figures it shows.
import type { KeyboardEvent } from 'react'
import type { Player } from './context'
import styles from './Player.module.css'

const RESTARTING = 'Intellect is closing and starting again. This takes a moment. Then sign in again.'
const STUCK = 'Nothing has happened for half a minute. Quit Intellect and open it again.'
const OLD = 'These figures may be old: Intellect has not heard from its engine.'

/**
 * A key that is pressed on a banner is the banner's: no page key, above all none that sends or
 * takes out an order, hears it. Escape passes, since it only ever takes something back.
 */
export function keepKeys(event: KeyboardEvent): void {
  if (event.key !== 'Escape') event.stopPropagation()
}

/** What became of the last command. */
export function CommandNotes({ restarting, stuck, refused }: Pick<Player, 'restarting' | 'stuck' | 'refused'>) {
  return (
    <>
      {restarting && !stuck && <p className={styles.note} role="status">{RESTARTING}</p>}
      {stuck && <p className={styles.bad} role="alert">{STUCK}</p>}
      {refused !== null && <p className={styles.bad} role="alert">{refused}</p>}
    </>
  )
}

/** `restart`: false where the banner above already says what a LOAD or a LEAVE is doing. */
export function Notes({ player, restart = true }: { player: Player; restart?: boolean }) {
  return (
    <>
      <CommandNotes restarting={restart && player.restarting} stuck={restart && player.stuck} refused={player.refused} />
      {player.known && !player.current && (
        <>
          <p className={styles.bad} role="status">{player.problem === null ? OLD : `${OLD} ${player.problem}`}</p>
          {player.problem !== null && <button type="button" className={styles.button} onClick={player.engine.player.retry}>Try again</button>}
        </>
      )}
    </>
  )
}
