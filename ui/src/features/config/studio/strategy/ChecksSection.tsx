import type { Catalogue, Check, StrategyBody } from '@/data/studio'
import { CheckCard } from './CheckCard'
import { ConfirmSettings } from './ConfirmSettings'
import { choosePreset, editConditions, gateOf, sidesOf } from './logic/strategy'
import styles from './Strategy.module.css'
const MARKET = ['instrument', 'vix'] as const
const STRIKE = ['strike'] as const
const SIDE_WORD = { CALL: 'calls', PUT: 'puts' } as const
interface Props { readonly body: StrategyBody; readonly onChange: (next: StrategyBody) => void; readonly catalogue: Catalogue; readonly issues: (section: string) => Check['issues'] }
/** What must be true before the strategy buys: a market check for each side it trades, and a check of the chosen strike's own chart (the VOG). Each is a ready-made check, off, or yours. */
export function ChecksSection({ body, onChange, catalogue, issues }: Props) {
  const presets = catalogue.strategy.presets
  const sides = sidesOf(body.direction)
  return (
    <>
      {sides.length === 0 ? <p className={styles.why}>Choose the sides it trades under Trigger, and a market check for each side appears here.</p> : null}
      {sides.map((side) => (
        <CheckCard key={side} title={`Market check, for ${SIDE_WORD[side]}`} why={`Buy ${SIDE_WORD[side]} only when the market agrees. It looks at instruments and the VIX, never at the strike.`} gate={gateOf(body, side)} catalogue={catalogue} allow={MARKET}
          issues={issues(`only_if.${side}`)} onPreset={(p) => { onChange(choosePreset(body, side, p, presets)) }} onConditions={(root) => { onChange(editConditions(body, side, root)) }} />
      ))}
      <CheckCard title="Strike check (VOG)" why="Reads the chosen strike's own bars, the same for a call and a put. If it says no, the entry is rejected." gate={body.confirm} catalogue={catalogue} allow={STRIKE} issues={issues('confirm')}
        onPreset={(p) => { onChange(choosePreset(body, 'CONFIRM', p, presets)) }} onConditions={(root) => { onChange(editConditions(body, 'CONFIRM', root)) }}>
        {body.confirm.preset === 'OFF' ? null : <ConfirmSettings confirm={body.confirm} onChange={(c) => { onChange({ ...body, confirm: c }) }} />}
      </CheckCard>
    </>
  )
}
