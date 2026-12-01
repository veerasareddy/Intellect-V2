import { useShell } from '@/shared/shell'
import type { Figure } from '../logic/today'
import styles from './Command.module.css'
/** The day at a glance: each figure links to the page that owns it. */
export function TodayStrip({ figures }: { readonly figures: readonly Figure[] }) {
  const { go } = useShell()
  return (
    <ul className={styles.today} aria-label="The day at a glance">
      {figures.map((f) => (
        <li key={f.key}>
          <button type="button" data-tone={f.tone} onClick={() => { go(f.to) }} title={`Open ${f.label}`}>
            <span>{f.label}</span><b>{f.value}</b>{f.note === null ? null : <small>{f.note}</small>}
          </button>
        </li>
      ))}
    </ul>
  )
}
