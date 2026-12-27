import { useCallback, useId, useState, type SyntheticEvent } from 'react'
import type { DefinitionKind, StudioTemplate } from '@/contract/types'
import { useCommandLock } from '@/shared/locks'
import { useModal } from '@/shared/useModal'
import styles from '../Studio.module.css'
import { create } from './logic/actions'
import { NEW, type Studio } from './logic/store'
import { KIND_WORDS } from './logic/view'
import { useAlive } from './useAlive'
import { useRead } from './useRead'

const HINT: Readonly<Record<DefinitionKind, string>> = {
  SCANNER: 'Fires when your conditions are true. A condition can look at any instrument, the VIX, or the option strike itself, each on its own time frame.',
  STRATEGY: 'Listens to scanners and decides how the trade is taken, protected and sized.',
}

/** The scanners that a strategy template listens to and that were not made yet, by name. */
function missing(template: StudioTemplate, all: readonly StudioTemplate[]): readonly string[] {
  return template.listens_to.flatMap((id) => {
    const scanner = all.find((t) => t.template === id)
    return scanner?.definition == null ? [scanner?.name ?? id] : []
  })
}

interface Props {
  readonly studio: Studio
  readonly kind: DefinitionKind
  readonly disabled: boolean
  readonly onClose: () => void
  readonly onMade: (id: string) => void
  /** Opens "New scanner" in place of this one. */
  readonly onScanner: () => void
}

/** A new draft, blank or from a template. It runs nothing until it is applied. */
export function NewDialog({ studio, kind, disabled, onClose, onMade, onScanner }: Props) {
  const ref = useModal(true)
  const titleId = useId()
  const ask = useCallback(() => studio.engine.templates(), [studio])
  const read = useRead(ask)
  const [picked, setPicked] = useState('')
  const [name, setName] = useState('')
  const [problem, setProblem] = useState<string | null>(null)
  const all = read !== null && 'data' in read ? read.data.templates : []
  const template = all.find((t) => t.template === picked) ?? null
  const needs = template === null ? [] : missing(template, all)
  const alive = useAlive()
  const lock = useCommandLock()
  const submit = (e: SyntheticEvent): void => {
    e.preventDefault()
    setProblem(null)
    void create(studio, template === null ? { kind, name } : { template: template.template }).then(({ outcome, id }) => {
      // A dialog that was closed opens nothing later; a refusal then stands above the list.
      if (!alive.current) return
      if (id !== null) onMade(id)
      else if (outcome?.ok === false) {
        setProblem(outcome.text)
        studio.dismiss(NEW)
      }
    })
  }
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onClose() }}>
      <form onSubmit={submit}>
        <h2 id={titleId} className={styles.dialogTitle}>New {KIND_WORDS[kind].toLowerCase()}</h2>
        <p className={styles.note}>{HINT[kind]}</p>
        <label className={styles.field}>
          <span>Start from</span>
          <select className={styles.select} value={picked} onChange={(e) => { setPicked(e.target.value); setProblem(null) }}>
            <option value="">Blank</option>
            {all.filter((t) => t.kind === kind).map((t) => <option key={t.template} value={t.template}>{t.name}</option>)}
          </select>
        </label>
        {read !== null && 'why' in read ? <p className={styles.problem} role="alert">The templates could not be read. {read.why}</p> : null}
        {template === null ? <label className={styles.field}><span>Name</span><input value={name} maxLength={60} autoComplete="off" placeholder={`New ${KIND_WORDS[kind].toLowerCase()}`} onChange={(e) => { setName(e.target.value) }} /></label>
          : <p className={styles.note}>{template.name}{template.reads.length === 0 ? '' : ` · needs prices of ${template.reads.join(', ')}`}</p>}
        {needs.length === 0 ? null : (
          <>
            <p className={styles.note} role="status">Make its scanners first: {needs.join(' and ')}.</p>
            <button type="button" className={styles.quiet} onClick={onScanner}>New scanner</button>
          </>
        )}
        {problem === null ? null : <p className={styles.problem} role="alert">{problem}</p>}
        <div className={styles.actions}>
          <button type="button" className={styles.quiet} onClick={onClose}>Cancel</button>
          {needs.length === 0 ? <button type="submit" className={styles.primary} {...lock(disabled)}>Create draft</button> : null}
        </div>
      </form>
    </dialog>
  )
}
