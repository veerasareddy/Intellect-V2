import type { Route } from '../logic/route'
import styles from './RouteChips.module.css'

interface Props { readonly route: Route; readonly onPick: (account: string) => void; readonly onLegend: () => void }

const BOOK = (route: Route): string => (route.environment === null ? '—' : route.simulated ? 'Simulator' : route.environment === 'live' ? 'LIVE' : 'PAPER')

/**
 * Where a manual order goes (REQ-UI-050), in the page header: the accounts the engine names, LIVE in red when it is real
 * money. Dry Run is in the top bar.
 */
export function RouteChips({ route, onPick, onLegend }: Props) {
  return (
    <>
      <span className={styles.route} data-real={route.real} data-ready={route.account !== null}>
        <b>Send to</b>
        <select className={styles.pick} aria-label="Send this order to" value={route.account ?? ''} disabled={route.choices.length === 0} onChange={(e) => { onPick(e.target.value) }}>
          {route.account === null ? <option value="">{route.choices.length === 0 ? '—' : 'Choose an account'}</option> : null}
          {route.choices.map((c) => <option key={c.account} value={c.account}>{c.label}</option>)}
        </select>
        <em>{BOOK(route)}{route.real ? ' · REAL MONEY' : ''}</em>
      </span>
      <button type="button" className={styles.keys} onClick={onLegend} title="Show keyboard shortcuts">⌨ Keys <kbd>?</kbd></button>
    </>
  )
}
