// Restart progress. After a restart the backend comes back in stages (broker, prices, chains,
// greeks); these functions turn a health snapshot into the checklist text and the "is it back" test.
import type { HealthSnapshot } from '@/data/health'

export const RESTART_KEY = 'intellect_v2_restart'
export const RESTART_WINDOW_MS = 90_000

interface Startup {
  readonly connected: boolean
  readonly hasPrices: boolean
  readonly chains: readonly string[]
  readonly greeksStreaming: boolean
}

export function startupOf(snapshot: HealthSnapshot): Startup {
  const { prices, symbols, system } = snapshot.data
  const chains = ['SPX', 'ES'].filter((s) => symbols[s]?.chain_loaded === true)
  const greeks = ['SPX', 'ES'].some((s) => (symbols[s]?.greeks_count ?? 0) > 0)
  return { connected: system.broker_connected, hasPrices: Boolean(prices.ES ?? prices.SPX), chains, greeksStreaming: greeks }
}

/** Back and trading: the system reports live, the broker is connected and prices are flowing. */
export const isBack = (snapshot: HealthSnapshot): boolean => {
  const s = startupOf(snapshot)
  return snapshot.status === 'live' && s.connected && s.hasPrices
}

export function checklist(s: Startup): string {
  const chains = s.chains.length > 0 ? `✓ Chains (${s.chains.join(' + ')})` : '… Chains'
  const parts = [s.connected ? '✓ IBKR' : '… IBKR', s.hasPrices ? '✓ Prices' : '… Prices', chains]
  if (s.chains.length > 0) parts.push(s.greeksStreaming ? '✓ Greeks' : '… Greeks')
  return parts.join('  ')
}

export function readyMessage(snapshot: HealthSnapshot): string {
  const { environment, dry_run } = snapshot.data.system
  const tag = environment.startsWith('live') ? (dry_run ? '🟡 LIVE·DRY' : '🔴 LIVE') : '🔵 PAPER'
  return `✓ System ready — ${tag}  ·  ${checklist(startupOf(snapshot))}`
}

export const warmingMessage = (elapsedSec: number, snapshot: HealthSnapshot): string =>
  `⏳ Warming up (${String(elapsedSec)}s) — ${checklist(startupOf(snapshot))}`

export interface SavedRestart {
  readonly ts: number
  readonly notice: string
}

/** A restart saved less than 90 seconds ago, so a page reload mid-restart can pick it up again. */
export function parseSavedRestart(raw: string | null, nowMs: number): SavedRestart | null {
  if (!raw) return null
  try {
    const value: unknown = JSON.parse(raw)
    if (typeof value !== 'object' || value === null) return null
    const { ts, notice } = value as { ts?: unknown; notice?: unknown }
    if (typeof ts !== 'number' || nowMs - ts >= RESTART_WINDOW_MS) return null
    return { ts, notice: typeof notice === 'string' ? notice : '⏳ Restart in progress…' }
  } catch {
    return null
  }
}
