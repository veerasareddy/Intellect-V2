import type { DashboardSummary, Mode, ReadinessItem } from '@/contract/types'
import { Stale } from '@/shared/Stale'
import type { Asked } from '@/shared/useAsked'
import { itemName } from '../logic/words'
import { SUMMARY_MS } from '../useDashboard'
import styles from './Board.module.css'
interface Light { readonly key: string; readonly name: string; readonly ok: boolean | null; readonly text: string }
const lightOf = (item: ReadinessItem): Light => ({
  key: `${item.item}:${'id' in item ? item.id : ''}`,
  name: itemName(item),
  ok: item.missing === null,
  text: item.missing === null ? 'Ready' : `${item.missing.message} (${item.missing.reason_code})`,
})
/** Dry Run and the kill switch, as the engine's topic `mode` says them; "—" while it has not. */
function modeLights(mode: Mode | null): Light[] {
  const dryRun = mode === null ? null : mode.dry_run[mode.environment]
  return [
    { key: 'dry-run', name: 'Dry Run', ok: null, text: dryRun === null ? '—' : dryRun ? 'On: automated entries are simulated' : 'Off' },
    { key: 'kill-switch', name: 'Kill switch', ok: mode === null ? null : !mode.kill_switch, text: mode === null ? '—' : mode.kill_switch ? 'Engaged: no new entries' : 'Released' },
  ]
}
const mark = (ok: boolean | null): string => (ok === null ? '•' : ok ? '✓' : '✕')
/** What an automated entry needs, light by light (REQ-UI-011): each says it is ready or names what is missing, in the engine's words. */
export function ReadinessStrip({ summary, mode }: { readonly summary: Asked<DashboardSummary>; readonly mode: Mode | null }) {
  const items = summary.data?.readiness ?? null
  return (
    <section className={styles.card} aria-label="Readiness">
      <header><h2>Readiness</h2></header>
      <Stale asked={summary} everyMs={SUMMARY_MS} className={styles.warn} />
      {items === null ? <p className={styles.quiet} role="status">{summary.problem === null ? 'Reading what entries need…' : `The readiness could not be read. ${summary.problem}`}</p> : null}
      <ul className={styles.lights}>
        {[...(items ?? []).map(lightOf), ...modeLights(mode)].map((light) => (
          <li key={light.key} data-ok={light.ok ?? 'none'}><span>{mark(light.ok)} {light.name}</span><b>{light.text}</b></li>
        ))}
      </ul>
    </section>
  )
}
