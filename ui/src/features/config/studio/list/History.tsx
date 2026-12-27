import { useCallback } from 'react'
import type { AppliedVersion, DefinitionDetail, DefinitionRow } from '@/contract/types'
import { etDateTime } from '@/shared/etTime'
import styles from '../Studio.module.css'
import type { Studio } from './logic/store'
import { useRead } from './useRead'

const CAUSE: Readonly<Record<AppliedVersion['cause'], string>> = { TEMPLATE: 'starter', OWNER_EDIT: 'your edit', ROLLBACK: 'rolled back', RESTORE: 'restored', IMPORT: 'imported' }
const STEP: Readonly<Record<DefinitionDetail['history'][number]['event'], string>> = { CREATED: 'Created', APPLIED: 'Applied', PAUSED: 'Paused', RESUMED: 'Resumed', ARCHIVED: 'Archived', RESTORED: 'Restored' }

function Versions({ detail }: { readonly detail: DefinitionDetail }) {
  return (
    <>
      {detail.versions.length === 0 ? <p className={styles.note}>A draft becomes version 1 when it is checked, previewed and applied.</p> : (
        <ol className={styles.versions} aria-label="Versions">
          {detail.versions.map((v) => (
            <li key={v.version}>
              <b>Version {v.version}</b> · {CAUSE[v.cause]} · {etDateTime(v.applied)}
              {v.problem === null ? null : <p className={styles.problem}>{v.problem.message}</p>}
            </li>
          ))}
        </ol>
      )}
      <p className={styles.sub}>What happened</p>
      <ol className={styles.versions} aria-label="What happened">
        {detail.history.map((step, i) => <li key={i}>{STEP[step.event]} · {etDateTime(step.at)}</li>)}
      </ol>
    </>
  )
}

const counted = (n: number): string => (n === 0 ? 'not applied yet' : `${String(n)} ${n === 1 ? 'version' : 'versions'}`)

/** The applied versions and what happened to the definition, read anew when its row changes. */
export function History({ studio, row }: { readonly studio: Studio; readonly row: DefinitionRow }) {
  const ask = useCallback(() => studio.engine.detail(row.id), [studio, row.id])
  const read = useRead(ask, row)
  if (read === null) return <p className={styles.note} role="status">Reading the history…</p>
  if ('why' in read) return <p className={styles.problem} role="alert">The history could not be read. {read.why}</p>
  return (
    <details className={styles.history}>
      <summary>History ({counted(read.data.versions.length)})</summary>
      <Versions detail={read.data} />
    </details>
  )
}
