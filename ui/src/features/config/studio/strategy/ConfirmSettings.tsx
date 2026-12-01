import type { StrategyBody } from '@/data/studio'
import { NumberField } from './Field'
import styles from './Strategy.module.css'
type Confirm = StrategyBody['confirm']
/** What the strike's chart must have before it may be trusted, and what happens when it does not. */
export function ConfirmSettings({ confirm, onChange }: { readonly confirm: Confirm; readonly onChange: (next: Confirm) => void }) {
  return (
    <details className={styles.edit}>
      <summary>Data it must have</summary>
      <div className={styles.row}>
        <NumberField label="Bars it must have" value={confirm.min_bars} min={50} max={2500} onChange={(v) => { onChange({ ...confirm, min_bars: v }) }} />
        <NumberField label="Newest bar at most" value={confirm.max_last_bar_age_min} min={1} max={60} unit="minutes old" onChange={(v) => { onChange({ ...confirm, max_last_bar_age_min: v }) }} />
        <NumberField label="Fresh bars" value={confirm.fresh_bars} min={0} max={50} onChange={(v) => { onChange({ ...confirm, fresh_bars: v }) }} />
        <NumberField label="After a no-go, wait" value={confirm.no_go_cooldown_s} min={30} max={3600} unit="seconds" onChange={(v) => { onChange({ ...confirm, no_go_cooldown_s: v }) }} />
      </div>
      <label className={styles.toggle}>
        <input type="checkbox" checked={confirm.bypass_when_short} onChange={(e) => { onChange({ ...confirm, bypass_when_short: e.target.checked }) }} />
        Go ahead anyway when the strike has too little data
      </label>
      {confirm.bypass_when_short ? <p className={styles.warn}>Trades taken this way show a BYPASSED badge. With this off, too little data rejects the entry.</p> : <p className={styles.why}>With this off, too little data rejects the entry. Missing data is never counted as a pass.</p>}
    </details>
  )
}
