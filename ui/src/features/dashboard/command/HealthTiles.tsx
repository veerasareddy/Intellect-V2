import { useShell } from '@/shared/shell'
import type { Tile } from '../logic/tiles'
import styles from './Command.module.css'
/** The five health tiles: one value each, what it says under it, and a press that opens the page that can fix it. */
export function HealthTiles({ tiles }: { readonly tiles: readonly Tile[] }) {
  const { go } = useShell()
  return (
    <ul className={styles.tiles} aria-label="Health">
      {tiles.map((t) => {
        const to = t.to
        const body = <><span>{t.label}</span><b>{t.value}</b><small>{t.note}</small></>
        return (
          <li key={t.key} data-tone={t.tone}>
            {to === null ? <div className={styles.tile}>{body}</div> : <button type="button" className={styles.tile} onClick={() => { go(to.page, to.section === undefined ? undefined : { section: to.section }) }}>{body}</button>}
          </li>
        )
      })}
    </ul>
  )
}
