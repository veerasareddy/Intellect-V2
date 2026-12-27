// Loading a day: which one, the capital the owner types, and what plays. The page proposes no
// figure. It refuses only what is not clearly an amount; the engine judges the figure itself.
import { useEffect, useState, type SyntheticEvent } from 'react'
import type { PlayedWith, PlayerSession } from '@/contract/types'
import { useCommandLock } from '@/shared/locks'
import type { Player } from './context'
import { Notes } from './Notes'
import { amountClear, kindText, runsText, sessionName } from './words'
import styles from './Player.module.css'

/** 33 §5, point 3. */
const INVENTED = 'This day is invented. Its results are never evidence for a strategy. It holds SPX and VIX only.'
const UNCLEAR = 'Check the amount: digits only, above zero.'

/** A recorded day runs with a copy of the owner's own, the sample day with the shipped ones (19 §4). */
const runsOf = (session: PlayerSession): PlayedWith => (session.kind === 'RECORDED' ? 'OWN' : 'SHIPPED')

function Choice({ runs }: { runs: PlayedWith }) {
  const shipped = runs === 'SHIPPED'
  return (
    <fieldset className={styles.choice}>
      <legend className={styles.label}>Settings and strategies</legend>
      <label className={styles.option}>
        <input type="radio" name="runs" checked={shipped} disabled={!shipped} readOnly /> {runsText('SHIPPED')}
      </label>
      <label className={styles.option}>
        <input type="radio" name="runs" checked={!shipped} disabled={shipped} readOnly aria-describedby={shipped ? 'own-closed' : undefined} /> {runsText('OWN')}
      </label>
      {shipped && <p id="own-closed" className={styles.note}>Not possible in this version yet.</p>}
    </fieldset>
  )
}

function Days({ sessions, chosen, choose }: { sessions: readonly PlayerSession[]; chosen: string; choose: (name: string) => void }) {
  return (
    <fieldset className={styles.choice}>
      <legend className={styles.label}>Day</legend>
      {sessions.map((one) => (
        <label key={one.session} className={styles.option}>
          <input type="radio" name="day" checked={one.session === chosen} onChange={() => { choose(one.session) }} />{' '}
          {sessionName(one.session, one.date)}, {kindText(one.kind)}
        </label>
      ))}
    </fieldset>
  )
}

export function LoadForm({ player, sessions }: { player: Player; sessions: readonly PlayerSession[] }) {
  const [name, setName] = useState(sessions[0]?.session ?? '')
  const [capital, setCapital] = useState('')
  const [unclear, setUnclear] = useState(false)
  const lock = useCommandLock()
  // A refusal is about what stood in the field, and the field is empty when the page is opened again.
  const { forget } = player
  useEffect(() => forget, [forget])
  const chosen = sessions.find((one) => one.session === name)
  if (chosen === undefined) return <p className={styles.note}>There is no day that can be played.</p>
  // With nothing typed the button is off, and so is the Enter key of the field.
  const submit = (event: SyntheticEvent) => {
    event.preventDefault()
    const amount = capital.trim()
    if (!amountClear(amount)) {
      forget()
      setUnclear(true)
      return
    }
    player.load(chosen.session, amount, runsOf(chosen))
  }
  return (
    <form className={styles.form} onSubmit={submit} autoComplete="off">
      <Days sessions={sessions} chosen={name} choose={setName} />
      {chosen.kind === 'SYNTHETIC' && <p className={styles.note}>{INVENTED}</p>}
      <label className={styles.label} htmlFor="start-capital">Starting capital in US dollars</label>
      <input id="start-capital" className={styles.input} inputMode="decimal" value={capital} disabled={player.busy}
        aria-describedby="start-capital-hint" aria-invalid={unclear} onChange={(event) => { setCapital(event.target.value); setUnclear(false) }} />
      <p id="start-capital-hint" className={styles.note}>Type the amount in digits, without commas. Intellect proposes no figure, and no real money is used.</p>
      {unclear && <p className={styles.bad} role="alert">{UNCLEAR}</p>}
      <Choice runs={runsOf(chosen)} />
      <p className={styles.note}>Loading closes Intellect and starts it again. You sign in again, and Leave brings you back.</p>
      <button type="submit" className={styles.button} {...lock(player.busy || capital.trim() === '', capital.trim() === '' ? 'Type the starting capital first.' : undefined)}>Load the day</button>
      <Notes player={player} restart={false} />
    </form>
  )
}
