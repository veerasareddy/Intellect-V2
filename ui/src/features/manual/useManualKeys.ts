import type { Manual } from '@/data/manual'
import type { PositionRow } from '@/data/positions'
import { useLocks } from '@/shared/locks'
import type { HotAction } from './logic/keymap'
import { DELTA_PRESETS } from './logic/ticket'
import type { StripAction } from './logic/stripText'
import { TRADED } from './logic/market'
import { useHotkeys } from './useHotkeys'
import type { TicketSession } from './useTicketSession'
interface KeyDeps {
  readonly data: Manual
  readonly session: TicketSession
  readonly selectedRow: PositionRow | null
  readonly legend: boolean
  readonly onLegend: (open: boolean) => void
  readonly onInstrument: (symbol: string) => void
  readonly onAsk: (a: StripAction) => void
}
function neighbour(data: Manual, step: 1 | -1): string | undefined {
  const tabs = data.instruments.filter((i) => TRADED.includes(i.symbol))
  return tabs[tabs.findIndex((i) => i.selected) + step]?.symbol
}
/** The keys that choose what to buy: delta, call or put, strike, instrument. */
function choose(a: HotAction, { data, session, onInstrument }: KeyDeps): void {
  switch (a.kind) {
    case 'delta': { const d = DELTA_PRESETS[a.index]; if (d !== undefined) session.pick(d); break }
    case 'right': session.dispatch({ kind: 'right', right: a.right }); break
    case 'strike': session.move(a.step); break
    case 'instrument': { const to = neighbour(data, a.step); if (to) onInstrument(to); break }
    default: break
  }
}
/** The keys that send or take back: arm, send, disarm, exit, cancel all, close all. The flow holds the lock of an entry itself. */
function act(a: HotAction, { session, selectedRow, onAsk }: KeyDeps, locked: boolean): void {
  const ask: KeyDeps['onAsk'] = (what) => { if (!locked) onAsk(what) }
  switch (a.kind) {
    case 'arm': session.flow.arm(); break
    case 'send': if (session.flow.staged?.mode === 'armed') session.flow.commit(); break
    case 'exit': if (selectedRow) ask({ kind: 'exit', row: selectedRow }); break
    case 'cancelAll': ask({ kind: 'cancel-all' }); break
    case 'flattenAll': ask({ kind: 'flatten-all' }); break
    default: break
  }
}
/** The Manual page's keys and what each one does (REQ-UI-021). The legend's open state belongs to the page, so its header button can open it too. */
export function useManualKeys(deps: KeyDeps): void {
  const { legend, onLegend } = deps
  const locked = useLocks().reducing !== null
  useHotkeys((a: HotAction) => {
    if (a.kind === 'legend') onLegend(!legend)
    else if (a.kind === 'escape') { if (legend) onLegend(false); else deps.session.flow.cancel() }
    else { choose(a, deps); act(a, deps, locked) }
  })
}
