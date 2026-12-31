import type { Position } from '@/contract/types'
import { useLocks } from '@/shared/locks'
import type { Action } from '@/shared/positions/plan'
import type { HotAction } from './logic/keymap'
import { TRADED } from './logic/market'
import { DELTA_PRESETS } from './logic/ticket'
import { useHotkeys } from './useHotkeys'
import type { TicketSession } from './useTicketSession'

interface KeyDeps {
  readonly symbol: string
  readonly session: TicketSession
  readonly selectedRow: Position | null
  readonly pending: (subject: string) => boolean
  readonly legend: boolean
  readonly onLegend: (open: boolean) => void
  readonly onInstrument: (symbol: string) => void
  readonly onAsk: (action: Action) => void
}

/** The keys that choose what to buy: delta, call or put, strike, instrument. */
function choose(a: HotAction, { symbol, session, onInstrument }: KeyDeps): void {
  switch (a.kind) {
    case 'delta': { const d = DELTA_PRESETS[a.index]; if (d !== undefined) session.pick(d); break }
    case 'right': session.dispatch({ kind: 'right', right: a.right }); break
    case 'strike': session.move(a.step); break
    case 'instrument': { const to = TRADED[TRADED.indexOf(symbol) + a.step]; if (to !== undefined) onInstrument(to); break }
    default: break
  }
}

/** The keys that send or take back: arm, send, disarm, exit, cancel all, close all. They obey the locks of the buttons. */
function act(a: HotAction, { session, selectedRow, pending, onAsk }: KeyDeps, locked: boolean): void {
  const ask = (action: Action, subject: string): void => { if (!locked && !pending(subject)) onAsk(action) }
  switch (a.kind) {
    case 'arm': session.flow.arm(); break
    case 'send': if (session.flow.staged?.mode === 'armed') session.flow.commit(); break
    case 'exit': if (selectedRow?.side === 'LONG') ask({ kind: 'sell', trade: selectedRow.trade_id }, selectedRow.trade_id); break
    case 'cancelAll': ask({ kind: 'cancel-all' }, 'cancel-all'); break
    case 'flattenAll': ask({ kind: 'sell-all' }, 'sell-all'); break
    default: break
  }
}

/** The Manual page's keys and what each one does (REQ-UI-021). */
export function useManualKeys(deps: KeyDeps): void {
  const { legend, onLegend } = deps
  const locked = useLocks().reducing !== null
  useHotkeys((a: HotAction) => {
    if (a.kind === 'legend') onLegend(!legend)
    else if (a.kind === 'escape') { if (legend) onLegend(false); else deps.session.flow.cancel() }
    else { choose(a, deps); act(a, deps, locked) }
  })
}
