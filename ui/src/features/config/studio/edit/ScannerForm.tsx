import type { CatalogueRule, ScannerBody } from '@/contract/types'
import { Choice, Whole } from './Fields'
import { EMPTY } from './logic/tree'
import { Tree } from './Tree'
import styles from './Edit.module.css'
/** The instruments that may be traded (ADR-0023). The engine refuses any other. */
const TRADED = [{ key: 'SPX', text: 'SPX' }, { key: 'SPY', text: 'SPY' }, { key: 'QQQ', text: 'QQQ' }] as const
const SIDES = [{ key: 'CALL', text: 'Calls' }, { key: 'PUT', text: 'Puts' }] as const
interface Props {
  readonly body: ScannerBody
  readonly rules: readonly CatalogueRule[]
  readonly disabled: boolean
  readonly onChange: (body: ScannerBody) => void
}
/** What a scanner looks for, and when it fires. */
export function ScannerForm({ body, rules, disabled, onChange }: Props) {
  return (
    <>
      <div className={styles.fields}>
        <Choice label="Trades" value={TRADED.find((one) => one.key === body.instrument)?.key ?? null} options={TRADED} disabled={disabled} onChange={(instrument) => { onChange({ ...body, instrument }) }} />
        <Choice label="Looks for" value={body.direction} options={SIDES} disabled={disabled} onChange={(direction) => { onChange({ ...body, direction }) }} />
        <Whole label="Waits after a fire, in seconds" value={body.cooldown_seconds} disabled={disabled} onChange={(cooldown) => { onChange({ ...body, cooldown_seconds: cooldown }) }} />
      </div>
      <h4 className={styles.heading}>It fires when</h4>
      <Tree tree={body.condition ?? EMPTY} rules={rules} lookAt={body.instrument} disabled={disabled} onChange={(condition) => { onChange({ ...body, condition }) }} />
    </>
  )
}
