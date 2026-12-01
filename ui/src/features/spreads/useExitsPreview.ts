import { useEffect, useState } from 'react'
import { previewExits, type ExitsPreview } from '@/data/spreads'
import { failureText } from '@/shared/failureText'
const DEBOUNCE_MS = 200
export type ExitsState =
  | { readonly status: 'idle' }
  | { readonly status: 'ready'; readonly preview: ExitsPreview }
  | { readonly status: 'refused'; readonly message: string }
/** Asks the engine what a take-profit and stop-loss would trigger at, as the owner types them. The last answer stays until the next arrives. */
export function useExitsPreview(tradeId: string | null, takeProfit: number | null, stopLoss: number | null): ExitsState {
  const [state, setState] = useState<ExitsState>({ status: 'idle' })
  useEffect(() => {
    if (tradeId === null || takeProfit === null || stopLoss === null) { setState({ status: 'idle' }); return }
    let alive = true
    const timer = setTimeout(() => {
      void previewExits(tradeId, takeProfit, stopLoss).then((r) => { if (alive) setState(r.ok ? { status: 'ready', preview: r.data } : { status: 'refused', message: failureText(r.failure) }) })
    }, DEBOUNCE_MS)
    return () => { alive = false; clearTimeout(timer) }
  }, [tradeId, takeProfit, stopLoss])
  return state
}
