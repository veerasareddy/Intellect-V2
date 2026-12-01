import type { OpenSpread } from '@/data/spreads'
import { FlashPrice } from '@/shared/FlashPrice'
import { PnlPill } from '@/shared/PnlPill'
import { signed } from '../logic/format'
import styles from './LiveLegs.module.css'
type Leg = OpenSpread['legs'][number]
interface Props { readonly legs: readonly Leg[]; readonly currency: string; readonly name: string; readonly position: boolean }
const cushion = (pts: number | null, em: number | null): string => (pts === null ? '' : `${pts < 0 ? 'breached by ' : ''}${Math.abs(pts).toFixed(1)} pts${em === null ? '' : ` · ${Math.abs(em).toFixed(1)} EM`}`)
/**
 * Every leg of a spread or an order, live: its own bid and ask update in place (and flash softly when they move). For a position it also
 * shows each leg's fill and result, and for each short strike how far the market is from it. Nothing is hidden behind a click.
 */
export function LiveLegs({ legs, currency, name, position }: Props) {
  return (
    <table className={styles.legs} aria-label={`Legs of ${name}`}>
      <thead>
        <tr>
          <th scope="col">Leg</th><th scope="col">Side</th>
          {position ? <th scope="col" data-num="true">Filled</th> : null}
          <th scope="col" data-num="true">Bid</th><th scope="col" data-num="true">Ask</th>
          {position ? <><th scope="col" data-num="true">P/L</th><th scope="col">Cushion</th></> : null}
        </tr>
      </thead>
      <tbody>
        {legs.map((l) => (
          <tr key={l.contract_id}>
            <td className={styles.label}>{l.label}</td>
            <td><span className={styles.side} data-side={l.side}>{l.side === 'SELL' ? 'Short' : 'Long'}</span></td>
            {position ? <td data-num="true">{l.fill_px.toFixed(2)}</td> : null}
            <td data-num="true"><FlashPrice value={l.bid} kind="bid" watch /></td>
            <td data-num="true"><FlashPrice value={l.ask} kind="ask" watch /></td>
            {position ? <><td data-num="true"><PnlPill pnl={l.pnl} text={signed(l.pnl, currency)} /></td><td className={styles.cushion}>{cushion(l.cushion_pts, l.cushion_em)}</td></> : null}
          </tr>
        ))}
      </tbody>
    </table>
  )
}
