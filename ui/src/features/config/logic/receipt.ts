// What the engine confirmed of a saved version, by when each change takes effect (REQ-UI-040,
// REQ-CFG-011). A field that the outcome lists as waiting waits; any other is in force or comes
// with the next trade, as the check said.
import type { ConfigChecked, ConfigWaitingItem } from '@/contract/types'
export type When = 'IN_FORCE' | 'NEXT_TRADE' | 'WHEN_FLAT' | 'AFTER_RESTART'
export interface Receipt {
  readonly version: number
  readonly items: readonly { readonly id: string; readonly state: When }[]
}
export function receiptOf(checked: ConfigChecked, version: number, waiting: readonly ConfigWaitingItem[]): Receipt {
  const items = checked.fields.filter((f) => f.problem === null).map((f) => {
    const waits = waiting.find((w) => w.field === f.field && w.version === version)
    if (waits !== undefined) return { id: f.field, state: waits.waits_for === 'RESTART' ? 'AFTER_RESTART' as const : 'WHEN_FLAT' as const }
    return { id: f.field, state: f.takes_effect === 'NEXT_TRADE' ? 'NEXT_TRADE' as const : 'IN_FORCE' as const }
  })
  return { version, items }
}
