import { useState, type ReactNode } from 'react'
import type { Edits, SettingField, Settings } from '@/data/settings'
import { layout, split } from '../logic/sections'
import { FieldRow } from './FieldRow'
import { MatrixTable } from './MatrixTable'
import styles from './SectionView.module.css'
type Section = Settings['groups'][number]['sections'][number]
interface Props { readonly section: Section; readonly fields: readonly SettingField[]; readonly edits: Edits; readonly problems: Readonly<Record<string, string>>; readonly onEdit: (next: Edits) => void; readonly extra?: ReactNode }
/**
 * One section: what it is for, then its settings with the basic ones first and the rest one click away (REQ-CFG-008). Settings that stand alone are
 * cards; settings that repeat for each instrument, shield, broker or structure are one table. Nothing here decides a value.
 */
export function SectionView({ section, fields, edits, problems, onEdit, extra }: Props) {
  const [all, setAll] = useState(false)
  const { plain, tables } = layout(fields)
  const grids = tables.map((t) => ({ table: t, ...split(t.rows) }))
  const cards = split(plain)
  const hidden = cards.advanced.length + grids.reduce((n, g) => n + g.advanced.length, 0)
  const card = (f: SettingField) => <FieldRow key={f.id} f={f} edits={edits} problem={problems[f.id] ?? null} onEdit={onEdit} />
  return (
    <section className={styles.section} aria-label={section.label}>
      <header className={styles.head}>
        <span className={styles.icon} aria-hidden="true">{section.icon}</span>
        <div><h2 className={styles.title}>{section.label}</h2><p className={styles.summary}>{section.summary}</p></div>
      </header>
      {extra}
      {grids.map((g) => ({ g, rows: all ? [...g.basic, ...g.advanced] : g.basic })).filter((x) => x.rows.length > 0).map((x) => <MatrixTable key={x.g.table.kind} table={x.g.table} rows={x.rows} edits={edits} problems={problems} onEdit={onEdit} />)}
      <div className={styles.rows}>{(all ? [...cards.basic, ...cards.advanced] : cards.basic).map(card)}</div>
      {hidden === 0 ? null : <button type="button" className={styles.more} aria-expanded={all} onClick={() => { setAll(!all) }}>Advanced · {hidden} {hidden === 1 ? 'setting' : 'settings'} {all ? '▴' : '▾'}</button>}
    </section>
  )
}
