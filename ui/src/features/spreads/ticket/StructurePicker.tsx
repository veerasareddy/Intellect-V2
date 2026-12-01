import type { SpreadSetup, SpreadStructure } from '@/data/spreads'
import styles from './Section.module.css'
import local from './StructurePicker.module.css'
const ABOUT: Readonly<Record<SpreadStructure, string>> = {
  CREDIT_SPREAD: 'Sell a nearer strike and buy a further one. You collect a credit and keep it if price stays away. Risk is capped.',
  DEBIT_SPREAD: 'Buy a nearer strike and sell a further one. You pay a debit and gain if price moves your way. Risk is what you paid.',
  IRON_CONDOR: 'A put and a call credit spread together. You keep the credit if price stays between them. Risk is capped on both sides.',
  STRADDLE: 'Buy the call and the put at one strike. You gain if price moves far, either way. Risk is what you paid.',
  STRANGLE: 'Buy an out-of-the-money call and put. Cheaper than a straddle, and needs a bigger move. Risk is what you paid.',
}
interface Props { readonly setup: SpreadSetup; readonly value: SpreadStructure; readonly onChange: (structure: SpreadStructure) => void }
/** The five structures. One turned off in Config is shown disabled with the reason, never hidden. */
export function StructurePicker({ setup, value, onChange }: Props) {
  return (
    <div className={styles.section}>
      <h3 className={styles.title}>1 · What do you want to trade?</h3>
      <div className={local.grid} role="group" aria-label="Structure">
        {setup.structures.map((s) => (
          <button key={s.key} type="button" className={local.option} aria-pressed={s.key === value} disabled={!s.enabled} title={s.enabled ? undefined : 'Turned off in Config'} onClick={() => { onChange(s.key) }}>
            {s.label}{s.enabled ? null : <small>off in Config</small>}
          </button>
        ))}
      </div>
      <p className={styles.hint}>{ABOUT[value]}</p>
    </div>
  )
}
