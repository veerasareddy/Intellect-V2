import type { Catalogue, CatalogueRule } from '@/data/studio'
import { defaultFrame, kindOf, sourceChoices } from './logic/defaults'
import styles from './Builder.module.css'
interface Props { readonly rule: CatalogueRule; readonly catalogue: Catalogue; readonly on: string; readonly frame: string; readonly onChange: (on: string, frame: string) => void }
/** What a condition looks at and the bar size it reads: an instrument, the VIX or the option strike, each with the sizes the engine builds for it. */
export function Where({ rule, catalogue, on, frame, onChange }: Props) {
  const frames = catalogue.frames[kindOf(catalogue, on)]
  return (
    <span className={styles.where}>
      <select className={styles.choice} aria-label="Look at" value={on} onChange={(e) => { onChange(e.target.value, defaultFrame(catalogue, e.target.value, frame)) }}>
        {on === '' ? <option value="">Choose…</option> : null}
        {sourceChoices(rule, catalogue).map((s) => <option key={s.value} value={s.value}>{s.label}</option>)}
      </select>
      <select className={styles.choice} aria-label="Time frame" value={frame} onChange={(e) => { onChange(on, e.target.value) }}>
        {frames.some((f) => f.value === frame) ? null : <option value="">Choose…</option>}
        {frames.map((f) => <option key={f.value} value={f.value}>{f.label}</option>)}
      </select>
      <span className={styles.dot} aria-hidden="true">·</span>
    </span>
  )
}
