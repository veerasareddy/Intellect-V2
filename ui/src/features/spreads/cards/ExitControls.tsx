import { useEffect, useState } from 'react'
import type { ExitsPreview, OpenSpread } from '@/data/spreads'
import { formatMoney } from '@/shared/money'
import { readPercent, STOP_LOSS_PRESETS, STOP_LOSS_PRESETS_DEBIT, stepPercent, TAKE_PROFIT_PRESETS } from '../logic/percent'
import { useExitsPreview, type ExitsState } from '../useExitsPreview'
import styles from './ExitControls.module.css'
interface Props { readonly s: OpenSpread; readonly busy: boolean; readonly problem: string | null; readonly onSave: (takeProfit: number, stopLoss: number) => void }
const signed = (n: number, currency: string): string => formatMoney(n, currency, { sign: true })
interface RuleProps { readonly label: string; readonly text: string; readonly presets: readonly number[]; readonly outcome: string | null; readonly tone: 'good' | 'bad'; readonly onText: (t: string) => void; readonly fallback: number }
function Rule({ label, text, presets, outcome, tone, onText, fallback }: RuleProps) {
  return (
    <div className={styles.rule}>
      <span className={styles.label}>{label}</span>
      <div className={styles.line}>
        <button type="button" className={styles.step} aria-label={`Lower ${label.toLowerCase()} by 5 points`} onClick={() => { onText(stepPercent(text, -5, fallback)) }}>−</button>
        <input className={styles.input} inputMode="decimal" aria-label={`${label} (%)`} aria-invalid={readPercent(text) === null} value={text} onChange={(e) => { onText(e.target.value) }} />
        <span className={styles.unit}>%</span>
        <button type="button" className={styles.step} aria-label={`Raise ${label.toLowerCase()} by 5 points`} onClick={() => { onText(stepPercent(text, 5, fallback)) }}>+</button>
      </div>
      <div className={styles.chips} role="group" aria-label={`${label} presets`}>{presets.map((n) => <button key={n} type="button" className={styles.chip} onClick={() => { onText(String(n)) }}>{n}%</button>)}</div>
      <p className={styles.outcome} data-tone={tone}>{outcome ?? 'Type a percentage to see the price it triggers at.'}</p>
    </div>
  )
}
const takeOutcome = (p: ExitsPreview | null, c: string): string | null => (p ? `Closes at ${formatMoney(p.take_profit_net, c)} · ${signed(p.take_profit_pnl, c)}` : null)
const stopOutcome = (p: ExitsPreview | null, c: string): string | null => (p ? `Closes at ${formatMoney(p.stop_loss_net, c)} · ${signed(p.stop_loss_pnl, c)}` : null)
function Findings({ state }: { state: ExitsState }) {
  if (state.status === 'refused') return <p className={styles.problem} role="alert">{state.message}</p>
  if (state.status !== 'ready') return null
  return <>{state.preview.problems.map((x) => <p key={x.code} className={styles.problem}>{x.message}</p>)}{state.preview.warnings.map((x) => <p key={x.code} className={styles.warn}>{x.message}</p>)}</>
}
/** True while the rules cannot be saved: a percentage is missing, or the engine refused them. */
const cannotSave = (tp: number | null, sl: number | null, state: ExitsState): boolean =>
  tp === null || sl === null || state.status === 'refused' || (state.status === 'ready' && state.preview.problems.length > 0)
function SaveBar({ id, dirty, disabled, busy, onSave, onUndo }: { id: string; dirty: boolean; disabled: boolean; busy: boolean; onSave: () => void; onUndo: () => void }) {
  return (
    <div className={styles.actions}>
      <button type="button" className={styles.save} disabled={disabled} onClick={onSave} aria-label={`Save the exit rules of ${id}`}>{dirty ? 'Save exits' : 'Exits saved'}</button>
      {dirty ? <button type="button" className={styles.reset} disabled={busy} onClick={onUndo}>Undo changes</button> : null}
    </div>
  )
}
/**
 * The two rules that close an open spread by themselves, editable right on the card: take profit and stop loss as percentages, with the price
 * each triggers at and the result there, worked out by the engine as you type. Save records the change on the trade.
 */
export function ExitControls({ s, busy, problem, onSave }: Props) {
  const [tp, setTp] = useState(String(s.exits.take_profit_pct))
  const [sl, setSl] = useState(String(s.exits.stop_loss_pct))
  useEffect(() => { setTp(String(s.exits.take_profit_pct)); setSl(String(s.exits.stop_loss_pct)) }, [s.exits.take_profit_pct, s.exits.stop_loss_pct])
  const takeProfit = readPercent(tp), stopLoss = readPercent(sl)
  const state = useExitsPreview(s.trade_id, takeProfit, stopLoss)
  const preview = state.status === 'ready' ? state.preview : null
  const dirty = takeProfit !== s.exits.take_profit_pct || stopLoss !== s.exits.stop_loss_pct
  const blocked = cannotSave(takeProfit, stopLoss, state)
  return (
    <div className={styles.box}>
      <h4 className={styles.title}>Exit rules <small>{s.exits.armed ? 'armed' : 'paused'}</small></h4>
      <div className={styles.rules}>
        <Rule label="Take profit" text={tp} presets={TAKE_PROFIT_PRESETS} outcome={takeOutcome(preview, s.currency)} tone="good" onText={setTp} fallback={s.exits.take_profit_pct} />
        <Rule label="Stop loss" text={sl} presets={s.credit ? STOP_LOSS_PRESETS : STOP_LOSS_PRESETS_DEBIT} outcome={stopOutcome(preview, s.currency)} tone="bad" onText={setSl} fallback={s.exits.stop_loss_pct} />
      </div>
      <Findings state={state} />
      {problem ? <p className={styles.problem} role="alert">{problem}</p> : null}
      <SaveBar id={s.trade_id} dirty={dirty} disabled={busy || !dirty || blocked} onSave={() => { if (takeProfit !== null && stopLoss !== null) onSave(takeProfit, stopLoss) }} onUndo={() => { setTp(String(s.exits.take_profit_pct)); setSl(String(s.exits.stop_loss_pct)) }} busy={busy} />
    </div>
  )
}
