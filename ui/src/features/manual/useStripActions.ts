import { useState } from 'react'
import { cancelAllOrders, cancelOrder, flattenAll, limitExit, limitExitAbove, marketExit, modifyOrder, type Accepted } from '@/data/positions'
import type { ApiResult } from '@/data/http'
import { failureText } from '@/shared/failureText'
import { doneText, type StripAction } from './logic/stripText'
interface Banner { readonly kind: 'ok' | 'error'; readonly text: string }
interface Actions {
  readonly action: StripAction | null
  readonly busy: boolean
  readonly banner: Banner | null
  readonly ask: (a: StripAction) => void
  readonly confirm: (price?: number, qty?: number) => void
  readonly dismiss: () => void
  readonly clearBanner: () => void
}
function run(a: StripAction, price: number | undefined, qty: number | undefined): Promise<ApiResult<Accepted>> {
  switch (a.kind) {
    case 'exit': return marketExit(a.row.allocation_id)
    case 'limit': return limitExit(a.row.allocation_id, price ?? 0)
    case 'sell-above': return limitExitAbove(a.row.allocation_id, a.pct)
    case 'modify': return modifyOrder(a.order.order_id, { ...(price === undefined ? {} : { limit: price }), ...(qty === undefined ? {} : { qty }) })
    case 'cancel': return cancelOrder(a.order.order_id)
    case 'cancel-all': return cancelAllOrders()
    case 'flatten-all': return flattenAll()
  }
}
/** The one open dialog on the strip, the command it runs, and the plain-words result. A command is never retried and never assumed to have worked. */
export function useStripActions(reload: () => void): Actions {
  const [action, setAction] = useState<StripAction | null>(null)
  const [busy, setBusy] = useState(false)
  const [banner, setBanner] = useState<Banner | null>(null)
  return {
    action, busy, banner, ask: setAction,
    confirm: (price, qty) => {
      if (!action || busy) return
      setBusy(true)
      void run(action, price, qty).then((result) => {
        setBusy(false); setAction(null)
        setBanner(result.ok ? { kind: 'ok', text: `${doneText(action)}: accepted by the engine.` } : { kind: 'error', text: `${doneText(action)}: ${failureText(result.failure)}` })
        reload()
      })
    },
    dismiss: () => { if (!busy) setAction(null) },
    clearBanner: () => { setBanner(null) },
  }
}
