import type { SpreadSetup } from '@/data/spreads'
import { DELTA_PRESETS, MAX_SHIFT, USES, widthsFor, type TicketForm } from '../logic/ticketForm'
import styles from './Section.module.css'
interface Props { readonly setup: SpreadSetup; readonly form: TicketForm; readonly onChange: (patch: Partial<TicketForm>) => void; readonly onSymbol: (symbol: string) => void }
function Chips({ label, options, value, onPick }: { label: string; options: readonly { key: string; text: string }[]; value: string; onPick: (key: string) => void }) {
  return (
    <div className={styles.field}>
      <span className={styles.label}>{label}</span>
      <div className={styles.chips} role="group" aria-label={label}>{options.map((o) => <button key={o.key} type="button" className={styles.chip} aria-pressed={o.key === value} onClick={() => { onPick(o.key) }}>{o.text}</button>)}</div>
    </div>
  )
}
function Shift({ shift, onChange }: { shift: number; onChange: (n: number) => void }) {
  const text = shift === 0 ? 'as the delta chose' : `${String(Math.abs(shift))} ${Math.abs(shift) === 1 ? 'strike' : 'strikes'} ${shift > 0 ? 'further' : 'closer'}`
  return (
    <div className={styles.field}>
      <span className={styles.label}>Move the short strikes</span>
      <div className={styles.chips} role="group" aria-label="Move the short strikes">
        <button type="button" className={styles.chip} disabled={shift <= -MAX_SHIFT} onClick={() => { onChange(shift - 1) }}>◀ Closer</button>
        <button type="button" className={styles.chip} disabled={shift >= MAX_SHIFT} onClick={() => { onChange(shift + 1) }}>Further ▶</button>
        <span className={styles.hint}>{text}</span>
      </div>
    </div>
  )
}
/** Where the strikes go: the instrument and the broker, then how far from the money (a delta), how wide, and a nudge strike by strike. */
export function StrikeFields({ setup, form, onChange, onSymbol }: Props) {
  const uses = USES[form.structure]
  const venue = setup.venues.find((v) => v.id === form.venue)
  return (
    <div className={styles.section}>
      <h3 className={styles.title}>2 · Which strikes?</h3>
      <div className={styles.row}>
        <label className={styles.field}><span className={styles.label}>Instrument</span><select className={styles.select} value={form.symbol} onChange={(e) => { onSymbol(e.target.value) }}>{setup.instruments.map((i) => <option key={i.symbol} value={i.symbol}>{i.symbol}</option>)}</select></label>
        <label className={styles.field}><span className={styles.label}>Broker</span><select className={styles.select} value={form.venue} onChange={(e) => { onChange({ venue: e.target.value }) }}>{setup.venues.map((v) => <option key={v.id} value={v.id} disabled={!v.linked}>{v.label}{v.linked ? (v.combo ? '' : ' (no combo orders)') : ' (not linked)'}</option>)}</select></label>
      </div>
      {venue && venue.linked && !venue.combo ? <p className={styles.problem} role="status">{venue.label} cannot take a combo order, so a spread cannot be sent there.</p> : null}
      {uses.right ? <Chips label="Side" options={[{ key: 'P', text: 'Put' }, { key: 'C', text: 'Call' }]} value={form.right} onPick={(k) => { onChange({ right: k === 'C' ? 'C' : 'P', shift: 0 }) }} /> : null}
      {uses.delta ? <Chips label="Short-strike delta" options={DELTA_PRESETS.map((d) => ({ key: String(d), text: d.toFixed(2) }))} value={String(form.delta)} onPick={(d) => { onChange({ delta: Number(d), shift: 0 }) }} /> : null}
      {uses.width ? <Chips label="Width (points)" options={widthsFor(setup, form.symbol).map((w) => ({ key: String(w), text: String(w) }))} value={String(form.width)} onPick={(w) => { onChange({ width: Number(w) }) }} /> : null}
      {uses.delta ? <Shift shift={form.shift} onChange={(shift) => { onChange({ shift }) }} /> : null}
    </div>
  )
}
