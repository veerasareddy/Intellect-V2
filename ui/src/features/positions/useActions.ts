import { useState } from 'react'
import { needsConfirmation } from './logic/policy'
import { acceptedText } from './logic/outcome'
import { failureText } from '@/shared/failureText'
import type { ManagementPolicy, PositionRow } from '@/data/positions'
import { planOf, type Action, type Banner } from './actions'
/** The currency of the position an action is about; actions on everything (close all, cancel all) have no price to show. */
const currencyOf = (a: Action): string | null => ('row' in a ? a.row.currency : 'order' in a ? a.order.currency : null)
interface Actions {
  readonly action: Action | null
  readonly busy: boolean
  readonly banner: Banner | null
  readonly ask: (action: Action) => void
  readonly choosePolicy: (row: PositionRow, to: ManagementPolicy) => void
  readonly confirm: (price?: number, qty?: number) => void
  readonly dismiss: () => void
  readonly clearBanner: () => void
}
/** The one open dialog, the command it runs, and the plain-words result. A command is never retried and never assumed to have worked. */
export function useActions(reload: () => void): Actions {
  const [action, setAction] = useState<Action | null>(null)
  const [busy, setBusy] = useState(false)
  const [banner, setBanner] = useState<Banner | null>(null)
  const execute = (a: Action, price?: number, qty?: number): void => {
    const plan = planOf(a, price, qty)
    setBusy(true)
    void plan.run().then((result) => {
      setBusy(false)
      setAction(null)
      setBanner(result.ok ? { kind: 'ok', text: acceptedText(plan.label, currencyOf(a), price, result.data.applied_limit) } : { kind: 'error', text: `${plan.label}: ${failureText(result.failure)}` })
      reload()
    })
  }
  return {
    action, busy, banner,
    ask: setAction,
    choosePolicy: (row, to) => {
      if (to === row.policy) return
      const next: Action = { kind: 'policy', row, to }
      if (needsConfirmation(row.policy, to)) setAction(next)
      else execute(next)
    },
    confirm: (price, qty) => { if (action) execute(action, price, qty) },
    dismiss: () => { if (!busy) setAction(null) },
    clearBanner: () => { setBanner(null) },
  }
}
