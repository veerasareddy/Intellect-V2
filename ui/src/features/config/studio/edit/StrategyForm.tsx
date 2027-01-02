import { useId, useState } from 'react'
import type { DefinitionRow, StrategyBody, StudioCatalogue } from '@/contract/types'
import { Choice, Whole } from './Fields'
import { GateField } from './GateField'
import styles from './Edit.module.css'
const DIRECTIONS = [{ key: 'CALL', text: 'Calls only' }, { key: 'PUT', text: 'Puts only' }, { key: 'BOTH', text: 'Calls and puts' }] as const
const STRIKES = [{ key: 'signal', text: 'The strike the scanner found' }, { key: 'delta', text: 'The strike nearest the target delta' }] as const
const STATE_WORDS: Readonly<Record<DefinitionRow['state'], string>> = { DRAFT: 'draft', ACTIVE: 'active', PAUSED: 'paused', ARCHIVED: 'archived' }
interface Part { readonly body: StrategyBody; readonly disabled: boolean; readonly onChange: (body: StrategyBody) => void }
/** The scanners it listens to, chosen by their ids; the list keeps the order in which they were chosen. */
function Scanners({ body, disabled, onChange, scanners }: Part & { readonly scanners: readonly DefinitionRow[] }) {
  const flip = (id: string): void => {
    const ids = body.scanner_ids.includes(id) ? body.scanner_ids.filter((one) => one !== id) : [...body.scanner_ids, id]
    onChange({ ...body, scanner_ids: ids })
  }
  const shown = scanners.filter((one) => one.state !== 'ARCHIVED' || body.scanner_ids.includes(one.id))
  return (
    <fieldset className={styles.scanners}>
      <legend>Listens to</legend>
      {shown.length === 0 ? <p className={styles.hint}>There is no scanner yet. Make one and apply it first.</p> : null}
      {shown.map((one) => (
        <label key={one.id}><input type="checkbox" checked={body.scanner_ids.includes(one.id)} disabled={disabled} onChange={() => { flip(one.id) }} />{one.name} <small>({STATE_WORDS[one.state]} · id {one.id})</small></label>
      ))}
    </fieldset>
  )
}
/** The windows in which it may enter, read in the strategy's own zone, which is named (05 §3a). */
function Windows({ body, disabled, onChange }: Part) {
  const [typed, setTyped] = useState(body.trade_windows.join(', '))
  const zone = body.time_zone ?? 'no zone given'
  const note = useId()
  return (
    <label className={styles.field}>
      Enters only in, {zone} time
      <input aria-describedby={note} disabled={disabled} value={typed} onChange={(e) => { setTyped(e.target.value); onChange({ ...body, trade_windows: e.target.value.split(',').map((one) => one.trim()).filter((one) => one !== '') }) }} />
      <small id={note}>Each window as from-to, such as 09:35-15:30, in {zone} time wherever this computer is.</small>
    </label>
  )
}
const sides = (body: StrategyBody): readonly ('call' | 'put')[] => (body.direction === 'CALL' ? ['call'] : body.direction === 'PUT' ? ['put'] : ['call', 'put'])
const strikeOf = (body: StrategyBody) => (body.strike_from_signal === null ? null : body.strike_from_signal ? 'signal' : 'delta')
interface Props extends Part { readonly catalogue: StudioCatalogue; readonly scanners: readonly DefinitionRow[] }
/** What a strategy listens to, when it may enter, and the gates of an entry. What it does not show keeps the value it has. */
export function StrategyForm({ body, disabled, onChange, catalogue, scanners }: Props) {
  const part = { body, disabled, onChange }
  const onlyIf = body.only_if ?? { call: null, put: null }
  const gate = { rules: catalogue.rules, lookAt: body.instrument, disabled }
  return (
    <>
      <Scanners {...part} scanners={scanners} />
      <div className={styles.fields}>
        <Choice label="Trades" value={body.direction} options={DIRECTIONS} disabled={disabled} onChange={(direction) => { onChange({ ...body, direction }) }} />
        <Choice label="Buys" value={strikeOf(body)} options={STRIKES} disabled={disabled} onChange={(strike) => { onChange({ ...body, strike_from_signal: strike === 'signal' }) }} />
        <Whole label="Waits after an entry, in minutes" value={body.cooldown_minutes} disabled={disabled} onChange={(minutes) => { onChange({ ...body, cooldown_minutes: minutes }) }} />
        <Whole label="Open trades at most" value={body.max_concurrent} disabled={disabled} onChange={(most) => { onChange({ ...body, max_concurrent: most }) }} />
      </div>
      <Windows {...part} />
      <h4 className={styles.heading}>Gates of an entry</h4>
      {sides(body).map((side) => (
        <GateField key={side} label={side === 'call' ? 'Only if, for calls' : 'Only if, for puts'} gate={onlyIf[side]} presets={catalogue.presets.only_if[side]} {...gate} onChange={(next) => { onChange({ ...body, only_if: { ...onlyIf, [side]: next } }) }} />
      ))}
      <GateField label="Confirm" gate={body.confirm} presets={catalogue.presets.confirm} {...gate} onChange={(confirm) => { onChange({ ...body, confirm }) }} />
      <p className={styles.hint}>The exits, the entry price and the size keep the values shown in the sentence above; this builder does not change them yet.</p>
    </>
  )
}
