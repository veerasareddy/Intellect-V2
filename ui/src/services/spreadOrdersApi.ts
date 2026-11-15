/**
 * API client for Spread Orders endpoints.
 *
 * All calls to /api/v2/manual/spread-*
 * @product Intellect Fin Lab
 */

import type {
  SpreadPreflightPayload,
  SpreadPreflightResult,
  SpreadQuickOrderPayload,
  SpreadOrderResult,
  SpreadClosePayload,
  SpreadModifyPayload,
  SpreadPosition,
  SpreadShieldConfig,
  VolatilityShieldConfig,
} from '../types/spread-orders'

const BASE = '' // same origin

// ═══════════════════════════════════════════════════════════════════════════════
// ORDER SUBMISSION
// ═══════════════════════════════════════════════════════════════════════════════

export async function submitSpreadPreflight(
  payload: SpreadPreflightPayload
): Promise<SpreadPreflightResult> {
  const res = await fetch(`${BASE}/api/v2/manual/spread-preflight`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  })
  if (!res.ok) {
    const err = await res.json().catch(() => ({ detail: `HTTP ${res.status}` }))
    throw new Error(typeof err?.detail === 'string' ? err.detail : err?.detail?.message || `HTTP ${res.status}`)
  }
  return res.json()
}

export async function submitSpreadQuickOrder(
  payload: SpreadQuickOrderPayload
): Promise<SpreadOrderResult> {
  const res = await fetch(`${BASE}/api/v2/manual/spread-quick-order`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  })
  const body = await res.json()
  if (!res.ok && body?.detail) {
    const detail = typeof body.detail === 'object' ? body.detail : { message: body.detail }
    return { ...detail, status: detail.status || 'error' } as any
  }
  return body
}


// ═══════════════════════════════════════════════════════════════════════════════
// POSITION MANAGEMENT
// ═══════════════════════════════════════════════════════════════════════════════

export async function closeSpread(payload: SpreadClosePayload): Promise<SpreadOrderResult> {
  const res = await fetch(`${BASE}/api/v2/manual/spread-close`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  })
  const body = await res.json()
  if (!res.ok && body?.detail) {
    const detail = typeof body.detail === 'object' ? body.detail : { message: body.detail }
    throw new Error(detail.message || `HTTP ${res.status}`)
  }
  return body
}

export async function modifyCloseOrder(payload: SpreadModifyPayload): Promise<any> {
  const res = await fetch(`${BASE}/api/v2/manual/spread-modify`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  })
  if (!res.ok) {
    const err = await res.json().catch(() => ({ detail: `HTTP ${res.status}` }))
    throw new Error(typeof err?.detail === 'string' ? err.detail : `HTTP ${res.status}`)
  }
  return res.json()
}

export async function cancelCloseOrder(tradeId: string): Promise<any> {
  const res = await fetch(`${BASE}/api/v2/manual/spread-cancel-close`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ trade_id: tradeId, confirm: true }),
  })
  if (!res.ok) {
    const err = await res.json().catch(() => ({ detail: `HTTP ${res.status}` }))
    throw new Error(typeof err?.detail === 'string' ? err.detail : `HTTP ${res.status}`)
  }
  return res.json()
}

// ═══════════════════════════════════════════════════════════════════════════════
// POSITIONS & HISTORY
// ═══════════════════════════════════════════════════════════════════════════════

export async function fetchSpreadPositions(): Promise<{
  positions: SpreadPosition[]
  count: number
}> {
  try {
    const res = await fetch(`${BASE}/api/v2/manual/spread-positions`)
    if (!res.ok) return { positions: [], count: 0 }
    return res.json()
  } catch {
    return { positions: [], count: 0 }
  }
}

export async function fetchSpreadHistory(limit = 50): Promise<{
  trades: SpreadPosition[]
  count: number
}> {
  try {
    const res = await fetch(`${BASE}/api/v2/manual/spread-history?limit=${limit}`)
    if (!res.ok) return { trades: [], count: 0 }
    return res.json()
  } catch {
    return { trades: [], count: 0 }
  }
}

// ═══════════════════════════════════════════════════════════════════════════════
// CONFIGURATION
// ═══════════════════════════════════════════════════════════════════════════════

export async function fetchSpreadConfig(): Promise<SpreadShieldConfig> {
  const res = await fetch(`${BASE}/api/v2/manual/spread-config`)
  if (!res.ok) throw new Error(`HTTP ${res.status}`)
  return res.json()
}

export async function updateSpreadConfig(config: SpreadShieldConfig): Promise<any> {
  const res = await fetch(`${BASE}/api/v2/manual/spread-config`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(config),
  })
  if (!res.ok) throw new Error(`HTTP ${res.status}`)
  return res.json()
}

export async function fetchVolatilityConfig(): Promise<VolatilityShieldConfig> {
  const res = await fetch(`${BASE}/api/v2/manual/spread-volatility-config`)
  if (!res.ok) throw new Error(`HTTP ${res.status}`)
  return res.json()
}

export async function updateVolatilityConfig(config: VolatilityShieldConfig): Promise<any> {
  const res = await fetch(`${BASE}/api/v2/manual/spread-volatility-config`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(config),
  })
  if (!res.ok) throw new Error(`HTTP ${res.status}`)
  return res.json()
}
