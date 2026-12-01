import { useId, useMemo, useState } from 'react'
import type { Catalogue, CatalogueRule } from '@/data/studio'
import { useModal } from '@/shared/useModal'
import { pieces } from './logic/sentence'
import styles from './Builder.module.css'
const preview = (rule: CatalogueRule): string => pieces(rule).map((p) => (p.kind === 'text' ? p.text : String(p.param.options?.find((o) => o.value === p.param.default)?.label ?? p.param.default))).join('')
/** Pick a condition: the catalogue by kind, searchable, each shown as the sentence it will read as. */
export function AddCondition({ catalogue, category, onPick, onClose }: { readonly catalogue: Catalogue; readonly category: string | null; readonly onPick: (rule: CatalogueRule) => void; readonly onClose: () => void }) {
  const ref = useModal(true)
  const titleId = useId()
  const [query, setQuery] = useState('')
  const groups = useMemo(() => {
    const wanted = catalogue.rules.filter((r) => (category === null || r.category === category) && `${r.label} ${preview(r)}`.toLowerCase().includes(query.trim().toLowerCase()))
    return [...new Set(wanted.map((r) => r.category))].map((category) => ({ category, rules: wanted.filter((r) => r.category === category) }))
  }, [catalogue, category, query])
  return (
    <dialog ref={ref} className={styles.palette} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onClose() }}>
      <header><h2 id={titleId}>Add a condition{category === null ? '' : ` · ${category}`}</h2><button type="button" aria-label="Close" onClick={onClose}>✕</button></header>
      <input type="search" aria-label="Search conditions" placeholder="Search: EMA, RSI, VWAP, volume…" value={query} onChange={(e) => { setQuery(e.target.value) }} />
      <div className={styles.paletteList}>
        {groups.length === 0 ? <p className={styles.hint}>Nothing matches. The catalogue offers {catalogue.rules.length} conditions.</p> : groups.map((g) => (
          <section key={g.category} aria-label={g.category}>
            <h3>{g.category}</h3>
            <ul>{g.rules.map((r) => <li key={r.type}><button type="button" onClick={() => { onPick(r) }}><b>{r.label}</b><span>{preview(r)}</span></button></li>)}</ul>
          </section>
        ))}
      </div>
    </dialog>
  )
}
