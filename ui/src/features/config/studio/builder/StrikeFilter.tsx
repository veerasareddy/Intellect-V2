import type { ScannerBody, StrikeFilter as Filter } from '@/data/studio'
import styles from './Builder.module.css'
const FIELDS: readonly { key: keyof Filter; label: string; step: number }[] = [{ key: 'price_min', label: 'Premium from', step: 0.05 }, { key: 'price_max', label: 'to', step: 0.05 }, { key: 'delta_min', label: 'Delta from', step: 0.05 }, { key: 'delta_max', label: 'to', step: 0.05 }]
/** Which option strikes are looked through. It appears when a condition looks at the option strike, because only then are strikes scanned one by one. */
export function StrikeFilter({ body, onChange }: { readonly body: ScannerBody; readonly onChange: (next: ScannerBody) => void }) {
  const filter = body.strike ?? { price_min: 2.5, price_max: 5, delta_min: 0.1, delta_max: 0.7 }
  return (
    <fieldset className={styles.strike}>
      <legend>Option strikes to look through</legend>
      <p className={styles.hint}>A condition above looks at the option strike, so each strike inside these limits is read on its own chart, and the one that fits best fires.</p>
      <div className={styles.strikeFields}>
        {FIELDS.map((f) => (
          <label key={f.key}>{f.label}<input type="number" aria-label={`${f.key.startsWith('price') ? 'Premium' : 'Delta'} ${f.key.endsWith('min') ? 'from' : 'to'}`} step={f.step} value={String(filter[f.key])} onChange={(e) => { onChange({ ...body, strike: { ...filter, [f.key]: e.target.value === '' ? 0 : Number(e.target.value) } }) }} /></label>
        ))}
      </div>
    </fieldset>
  )
}
