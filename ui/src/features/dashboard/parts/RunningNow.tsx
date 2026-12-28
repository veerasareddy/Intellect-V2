import type { Definitions } from '@/contract/types'
import { useShell } from '@/shared/shell'
import type { Asked } from '@/shared/useAsked'
import styles from './Board.module.css'
const said = (n: number, one: string, many: string): string => `${String(n)} ${n === 1 ? one : many}`
function Body({ list }: { readonly list: Definitions }) {
  const active = list.definitions.filter((d) => d.state === 'ACTIVE')
  const scanners = active.filter((d) => d.kind === 'SCANNER').length
  const strategies = active.filter((d) => d.kind === 'STRATEGY').length
  const paused = list.definitions.filter((d) => d.state === 'PAUSED').length
  const drafts = list.definitions.filter((d) => d.state === 'DRAFT').length
  return (
    <>
      <p className={styles.sentence}>
        {active.length === 0 ? 'Nothing is running.' : `${said(scanners, 'scanner', 'scanners')} and ${said(strategies, 'strategy', 'strategies')} running.`}
        {paused === 0 ? null : ` ${said(paused, 'is', 'are')} paused.`}
      </p>
      {active.length === 0 ? null : <ul>{active.map((d) => <li key={d.id}><b>{d.name}</b><span>{d.kind === 'STRATEGY' ? 'Strategy' : 'Scanner'} · {d.sentence}</span></li>)}</ul>}
      {drafts === 0 ? null : <p className={styles.quiet}>{drafts} in draft, running nothing.</p>}
    </>
  )
}
/** The scanners and strategies that run, as the engine lists them, and the way to the Studio to change them. */
export function RunningNow({ running }: { readonly running: Asked<Definitions> }) {
  const { go } = useShell()
  return (
    <section className={styles.card} aria-label="What is running">
      <header><h2>What is running</h2><button type="button" onClick={() => { go('config', { section: 'studio' }) }}>Open the Studio ›</button></header>
      {running.problem === null ? null : <p className={styles.warn} role="status">The scanners and strategies could not be read. {running.problem}</p>}
      {running.data === null ? (running.problem === null ? <p className={styles.quiet} role="status">Reading what is running…</p> : null) : <Body list={running.data} />}
    </section>
  )
}
