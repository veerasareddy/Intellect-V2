import type { StrategyBody, StrategyPart } from '@/data/studio'
import { Choice, NumberField, Problems } from './Field'
import styles from './Strategy.module.css'
interface Props { readonly body: StrategyBody; readonly onChange: (next: StrategyBody) => void; readonly part: StrategyPart; readonly issues: readonly { code: string; message: string }[] }
const pct = (v: number): string => `${String(Math.round(v * 1000) / 10)}%`
/** How the strategy buys: the strike by delta, the price it offers, how long it waits for a fill. A market order is not offered: a 0DTE option can fill far from its quote. */
export function BuySection({ body, onChange, part, issues }: Props) {
  const buy = body.buy
  return (
    <section className={styles.card} aria-label="Buy" data-bad={issues.length > 0}>
      <h5>Buy</h5>
      <p className={styles.why}>A scanner that looks at option strikes picks its own strike. For the others the strike nearest this delta is used; none inside the tolerance means no trade.</p>
      <Problems issues={issues} />
      <div className={styles.row}>
        <NumberField label="Delta to aim for" value={buy.target_delta} min={0.05} max={0.7} step={0.05} onChange={(v) => { onChange({ ...body, buy: { ...buy, target_delta: v } }) }} />
        <span className={styles.field}><span>Offer the price of</span>
          <Choice label="Offer the price of" value={buy.price_basis} options={part.price_bases.map((b) => ({ value: b.value as 'BID' | 'MID' | 'ASK', label: b.value === 'MID' ? 'Mid' : b.value === 'BID' ? 'Bid' : 'Ask' }))} onChange={(v) => { onChange({ ...body, buy: { ...buy, price_basis: v } }) }} />
        </span>
        <NumberField label="Below that price by" value={buy.discount_pct} min={0} max={0.3} step={1} percent unit="%" onChange={(v) => { onChange({ ...body, buy: { ...buy, discount_pct: v } }) }} />
        <NumberField label="Cancel if not filled in" value={buy.timeout_s} min={30} max={1800} unit="seconds" onChange={(v) => { onChange({ ...body, buy: { ...buy, timeout_s: v } }) }} />
      </div>
    </section>
  )
}
/** How a trade is protected: the profit target, and which shield guards it. The shield's own numbers are set in Config → Shields and shown here as they are. */
export function ProtectSection({ body, onChange, part, issues }: Props) {
  const shield = part.shields[body.protect.shield]
  return (
    <section className={styles.card} aria-label="Exit" data-bad={issues.length > 0}>
      <h5>Exit</h5>
      <p className={styles.why}>One shield guards each trade. The target is fixed at entry.</p>
      <Problems issues={issues} />
      <div className={styles.row}>
        <NumberField label="Profit target" value={body.protect.target_pct} min={0.01} max={5} step={1} percent unit="%" onChange={(v) => { onChange({ ...body, protect: { ...body.protect, target_pct: v } }) }} />
        <span className={styles.field}><span>Shield</span>
          <Choice label="Shield" value={body.protect.shield} options={[{ value: 'RAPID', label: 'Rapid' }, { value: 'DAY', label: 'Day' }]} onChange={(v) => { onChange({ ...body, protect: { ...body.protect, shield: v } }) }} />
        </span>
      </div>
      <p className={styles.facts} aria-label="What this shield does">
        <b>{body.protect.shield === 'RAPID' ? 'Rapid' : 'Day'} shield:</b> hard stop at a loss of <b>{pct(shield.hard_stop_pct)}</b>, {shield.soft_stop_pct === null ? 'no soft stop' : <>soft stop at <b>{pct(shield.soft_stop_pct)}</b></>}, time stop after <b>{shield.time_stop_minutes} minutes</b>, longest hold <b>{shield.max_hold_minutes} minutes</b>. These are set once for every strategy in Config → Shields.
      </p>
    </section>
  )
}
/** The wealth plan that sizes each trade. */
export function SizeSection({ body, onChange, part, issues }: Props) {
  return (
    <section className={styles.card} aria-label="Size" data-bad={issues.length > 0}>
      <h5>Size</h5>
      <p className={styles.why}>With no plan chosen, each trade uses the custom amount set in Config (Manual ticket capital). A wealth plan, when chosen, sizes it to the cent.</p>
      <Problems issues={issues} />
      <label className={styles.field}><span>Size each trade by</span>
        <select value={body.size.wealth_plan ?? ''} onChange={(e) => { onChange({ ...body, size: { wealth_plan: e.target.value === '' ? null : e.target.value } }) }}>
          <option value="">The configured amount (${part.default_amount.toLocaleString('en-US')})</option>
          {part.plans.map((p) => <option key={p} value={p}>Wealth plan {p}</option>)}
        </select>
      </label>
      <p className={styles.why}>Orders go to the execution broker set in Connect.</p>
    </section>
  )
}
