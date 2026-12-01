// The "FEEDS:" strip: is each data feed ready to trade on?
import type { FlowEnvelope } from '@/data/flow'
import type { HealthSnapshot, SymbolInfo } from '@/data/health'
import type { OptionReadiness } from '@/data/system'

export type ReadyTone = 'ready' | 'loading' | 'failed' | 'closed' | 'error'

export interface ReadyItem {
  readonly label: string
  readonly tone: ReadyTone
  readonly text: string
  readonly title?: string
}

export function chainReadiness(info: SymbolInfo | undefined): { tone: ReadyTone; text: string } {
  if (info?.delta50?.C.status === 'outside_rth' || info?.session_active === false) return { tone: 'closed', text: 'Outside RTH' }
  if (info?.chain_loaded) return { tone: 'ready', text: 'Ready' }
  if ((info?.greeks_count ?? 0) > 0) return { tone: 'loading', text: 'Warming' }
  return { tone: 'loading', text: 'Loading' }
}

export function flowReadiness(snapshot: FlowEnvelope | null, samples: number): { tone: ReadyTone; text: string } {
  if (snapshot?.status === 'failed' || snapshot?.status === 'error') return { tone: 'failed', text: 'No data' }
  if (samples > 10) return { tone: 'ready', text: 'Ready' }
  if (samples > 0 || snapshot?.status === 'warming') return { tone: 'loading', text: `Warming (${String(samples)})` }
  return { tone: 'loading', text: 'Loading' }
}

/** Option-history readiness for the instrument: 100% ready, 80%+ warming, below that a warning. */
export function optionBarsItem(data: OptionReadiness | null): ReadyItem | null {
  if (!data || data.strikes_total === 0) return null
  const pct = Math.round(data.pct_ready)
  const eta = data.eta_minutes
  const left = data.states.LISTED_LATE + data.states.VENDOR_UNAVAILABLE
  const title = `${String(data.strikes_ready)}/${String(data.strikes_total)} strikes ready`
    + (data.strikes_warming > 0 ? `, ${String(data.strikes_warming)} warming` : '')
    + (data.strikes_empty > 0 ? `, ${String(data.strikes_empty)} not started` : '')
    + (left > 0 ? `; ${String(left)} listed late or unavailable, left out and named on the Options page` : '')
    + (eta ? ` — ETA ~${String(eta)} min` : '')
  const label = `${data.symbol} Bars`
  if (data.pct_ready >= 100) return { label, tone: 'ready', text: 'Ready', title }
  if (data.pct_ready >= 80) return { label, tone: 'loading', text: `${String(pct)}%${eta ? ` (~${String(eta)}m)` : ''}`, title }
  return { label, tone: 'error', text: `${String(pct)}% ⚠${eta ? ` ~${String(eta)}m` : ''}`, title }
}

export function feedReadiness(snapshot: HealthSnapshot, flow: { tone: ReadyTone; text: string }): readonly ReadyItem[] {
  const { prices, symbols, instrument } = snapshot.data
  const configured = (instrument.configured_trade ?? 'ES').toUpperCase()
  const priced = prices.ES != null || prices.SPX != null
  const items: ReadyItem[] = [
    { label: 'Price', tone: priced ? 'ready' : 'loading', text: priced ? 'Ready' : 'Loading' },
    { label: 'ES Chain', ...chainReadiness(symbols.ES) },
    { label: 'SPX Chain', ...chainReadiness(symbols.SPX) },
  ]
  if (configured !== 'ES' && configured !== 'SPX') items.push({ label: `${configured} Chain`, ...chainReadiness(symbols[configured]) })
  items.push({ label: '0DTE Flow', ...flow })
  return items
}
