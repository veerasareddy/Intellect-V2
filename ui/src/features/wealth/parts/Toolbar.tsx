import type { Wealth } from '@/data/wealth'
import { useCommandLock } from '@/shared/locks'
import type { Dialog } from '../useOwner'
import styles from './Toolbar.module.css'
interface ToolbarProps { readonly w: Wealth; readonly busy: boolean; readonly onView: (plan: string) => void; readonly onOpen: (dialog: Dialog) => void }
/** Pick which plan to look at, make it the active one, and the owner's actions on it. Every action names the plan it applies to. */
export function Toolbar({ w, busy, onView, onOpen }: ToolbarProps) {
  const active = w.plans.find((p) => p.plan === w.plan)?.active ?? false
  const lock = useCommandLock()
  return (
    <div className={styles.bar}>
      <label className={styles.pick}><span>Plan</span>
        <select value={w.plan} onChange={(e) => { onView(e.target.value) }}>{w.plans.map((p) => <option key={p.plan} value={p.plan}>{p.plan}{p.active ? ' (active)' : ''}</option>)}</select>
      </label>
      {active ? <span className={styles.on}>ACTIVE PLAN</span> : (
        <>
          <span className={styles.off}>Viewing only: not the active plan</span>
          <button type="button" className={styles.button} {...lock(busy)} onClick={() => { onOpen('activate') }}>Make active</button>
        </>
      )}
      <span className={styles.gap} />
      <button type="button" className={styles.button} onClick={() => { onOpen('verify') }}>✓ Verify ledger</button>
      <button type="button" className={styles.button} {...lock(busy)} onClick={() => { onOpen('withdraw') }}>Withdraw</button>
      <button type="button" className={styles.button} {...lock(busy)} onClick={() => { onOpen('adjust') }}>Adjust</button>
      <button type="button" className={styles.danger} {...lock(busy)}onClick={() => { onOpen('reset') }}>Reset plan</button>
    </div>
  )
}
