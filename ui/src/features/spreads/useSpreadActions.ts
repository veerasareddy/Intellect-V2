import { useState } from 'react'
import { cancelSpreadOrder, changeOrderPrice, closeSpread, setExits, type ApiResultLike } from '@/data/spreads'
import { failureText } from '@/shared/failureText'
interface Banner { readonly kind: 'ok' | 'error'; readonly text: string }
interface SpreadActions {
  readonly busy: boolean
  readonly banner: Banner | null
  /** The refusal of the last command run from a card, in words, for the card it was about. */
  readonly problemFor: (key: string) => string | null
  readonly clearBanner: () => void
  readonly say: (text: string) => void
  readonly closeNow: (tradeId: string) => Promise<boolean>
  readonly closeAt: (tradeId: string, net: string) => Promise<boolean>
  readonly changePrice: (orderId: string, ref: string, net: string) => Promise<boolean>
  readonly cancelOrder: (orderId: string, ref: string) => Promise<boolean>
  readonly saveExits: (tradeId: string, takeProfit: number, stopLoss: number) => Promise<boolean>
}
/** Every command a spread row can send. A success is said in words and refreshes the page; a refusal names its reason and nothing is retried. */
export function useSpreadActions(reload: () => void): SpreadActions {
  const [busy, setBusy] = useState(false)
  const [banner, setBanner] = useState<Banner | null>(null)
  const [problem, setProblem] = useState<{ key: string; text: string } | null>(null)
  async function run(key: string, label: string, call: () => Promise<ApiResultLike>, success: string, onCard: boolean): Promise<boolean> {
    setBusy(true); setProblem(null)
    const r = await call()
    setBusy(false)
    if (r.ok) { setBanner({ kind: 'ok', text: success }); reload(); return true }
    if (onCard) setProblem({ key, text: failureText(r.failure) })
    else setBanner({ kind: 'error', text: `${label}: ${failureText(r.failure)}` })
    return false
  }
  return {
    busy, banner, problemFor: (key) => (problem?.key === key ? problem.text : null),
    clearBanner: () => { setBanner(null) }, say: (text) => { setBanner({ kind: 'ok', text }) },
    closeNow: (id) => run(id, `Close ${id}`, () => closeSpread(id), `Closing ${id}: the engine accepted the close. The card shows the fill.`, false),
    closeAt: (id, net) => run(`${id}:close`, `Close ${id}`, () => closeSpread(id, net), `Close order for ${id} sent at ${net}. It waits in Working orders until the market reaches it.`, true),
    changePrice: (orderId, ref, net) => run(orderId, `Change ${ref}`, () => changeOrderPrice(orderId, net), `The price of ${ref} is now ${net}.`, true),
    cancelOrder: (orderId, ref) => run(orderId, `Cancel ${ref}`, () => cancelSpreadOrder(orderId), `The order for ${ref} was cancelled.`, false),
    saveExits: (id, tp, sl) => run(id, `Exits of ${id}`, () => setExits(id, tp, sl), `Exits of ${id} saved: take profit ${String(tp)}%, stop loss ${String(sl)}%. The change is recorded on the trade.`, true),
  }
}
