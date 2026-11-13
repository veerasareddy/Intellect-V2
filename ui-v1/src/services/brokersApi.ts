/**
 * Brokers API — one status source for every screen.
 * Backend: backend/app/api/routes/brokers.py (BrokerConnectionService).
 */

export type BrokerName = 'ibkr' | 'tastytrade' | 'tradier' | 'schwab'
/** 'unavailable' = the broker's support is not installed on this server; retrying cannot help. */
export type BrokerState = 'connected' | 'not_connected' | 'not_linked' | 'needs_signin' | 'error' | 'unavailable'

export interface BrokerStatus {
  broker: BrokerName
  label: string
  state: BrokerState
  backing: 'broker' | 'simulator' | 'none'
  mode: 'paper' | 'live'
  linked: boolean
  account_id: string
  /** What a person recognises (account number, or "…last4" of an API hash). */
  account_label: string
  /** null = unknown. Never shown as $0. */
  net_liquidation: number | null
  buying_power: number | null
  currency: string
  roles: Array<'data' | 'engine'>
  action: 'connect' | 'signin' | 'retry' | 'none'
  detail: string
  refusal: string
}

export interface EngineRoles {
  data_broker: BrokerName
  execution_broker: BrokerName
  data_feed_in_effect: BrokerName
  data_feed_restart_required: boolean
  can_edit: boolean
}

export interface ApiResult<T = unknown> {
  ok: boolean
  status: number
  data: T & { detail?: string; error?: string; refusal?: string }
}

export function authHeaders(): Record<string, string> {
  const token = localStorage.getItem('intellect_auth_token') ?? ''
  return { 'Content-Type': 'application/json', ...(token ? { Authorization: `Bearer ${token}` } : {}) }
}

async function call<T>(method: string, url: string, body?: unknown): Promise<ApiResult<T>> {
  try {
    const res = await fetch(url, {
      method, headers: authHeaders(), body: body === undefined ? undefined : JSON.stringify(body),
    })
    let data: any = {}
    try { data = await res.json() } catch { /* empty body */ }
    return { ok: res.ok, status: res.status, data }
  } catch (e) {
    return { ok: false, status: 0, data: { detail: 'Network error — is the platform running?' } as any }
  }
}

// ── Instant refresh across screens ───────────────────────────────────────────
// After any broker change, every broker view in the app (Brokers page, Manual
// Orders chips) refreshes at once instead of on its next 5 s poll.
export const BROKERS_CHANGED_EVENT = 'intellect:brokers-changed'

export function onBrokersChanged(handler: () => void): () => void {
  window.addEventListener(BROKERS_CHANGED_EVENT, handler)
  return () => window.removeEventListener(BROKERS_CHANGED_EVENT, handler)
}

async function mutate<T>(method: string, url: string, body?: unknown): Promise<ApiResult<T>> {
  const r = await call<T>(method, url, body)
  // Even a refused change can have moved state (e.g. CONNECT_FAILED after the
  // mode was saved), so every view re-reads the backend.
  window.dispatchEvent(new Event(BROKERS_CHANGED_EVENT))
  return r
}

export const fetchBrokers = () =>
  call<{ brokers: BrokerStatus[]; engine: EngineRoles }>('GET', '/api/brokers')

export const connectBroker = (broker: BrokerName) =>
  mutate<{ success: boolean; status: BrokerStatus }>('POST', `/api/brokers/${broker}/connect`)

export const setBrokerMode = (broker: BrokerName, mode: 'paper' | 'live') =>
  mutate<{ success: boolean; status: BrokerStatus; detail?: string }>('PUT', `/api/brokers/${broker}/mode`, { mode })

export const setEngineRoles = (data_broker: BrokerName, execution_broker: BrokerName) =>
  mutate<{ success: boolean; data_feed_restart_required: boolean }>('PUT', '/api/brokers/roles', { data_broker, execution_broker })

/** Disconnect and forget the saved sign-in. Refused (named) while in use. */
export const removeBroker = (broker: BrokerName) =>
  mutate<{ success: boolean; status: BrokerStatus }>('DELETE', `/api/brokers/${broker}`)

// ── Credential entry (existing, vault-backed endpoints) ─────────────────────

export const saveTastytradeToken = (refresh_token: string) =>
  call('POST', '/api/user/brokers/tastytrade/save-token', { refresh_token })

export const linkTradier = (api_token: string, account_id: string) =>
  call('POST', '/api/user/brokers/link', {
    broker: 'tradier', environment: 'paper',
    credentials: { api_token, ...(account_id ? { account_id } : {}) },
  })

/** Only needed when no Schwab developer app is configured (user's or system-level). */
export const linkSchwabApp = (app_key: string, app_secret: string) =>
  call('POST', '/api/user/brokers/link', {
    broker: 'schwab', environment: 'paper', credentials: { app_key, app_secret },
  })

export const startSchwabSignin = () =>
  call<{ auth_url?: string }>('POST', '/api/user/brokers/schwab/oauth/auth-url')

export const restartPlatform = (confirm_open_positions = false) =>
  call('POST', '/api/system/restart', { confirm_open_positions })

/** Human message for a failed call — always names the reason. */
export function errorText(r: ApiResult<any>): string {
  const d = r.data || {}
  const st = (d as any).status as BrokerStatus | undefined
  return (
    (typeof d.detail === 'string' && d.detail) ||
    (typeof d.error === 'string' && d.error) ||
    (st && st.detail) ||
    (d.refusal ? REFUSAL_TEXT[d.refusal] || d.refusal : '') ||
    `Request failed (HTTP ${r.status})`
  )
}

export const REFUSAL_TEXT: Record<string, string> = {
  OPEN_POSITIONS: 'This broker has open positions. Close them before switching.',
  WORKING_ORDERS: 'This broker has working orders. Cancel them before switching.',
  UNRESOLVED_OUTBOX_COMMANDS: 'Orders for this broker are still being processed. Try again in a moment.',
  POSITIONS_UNREADABLE: 'Could not read positions from the broker, so nothing was changed.',
  ORDERS_UNREADABLE: 'Could not read working orders from the broker, so nothing was changed.',
  OUTBOX_UNREADABLE: 'Could not confirm order state, so nothing was changed.',
  DATA_BROKER_IN_USE: 'This broker is your market-data source. Change "Market data from" first.',
  LIVESIM_ACTIVE: 'A simulation run is active. Real brokers cannot be connected.',
  NOT_LINKED: 'Connect your account first.',
  EXECUTION_BROKER_NOT_CONNECTED: 'Connect that broker first, then choose it for automated trades.',
  EXECUTION_BROKER_IN_USE: 'Automated trades go to this broker. Choose another broker in step 3 first.',
  DATA_BROKER_NOT_LINKED: 'Connect Tastytrade first to use it for market data.',
  NOT_A_DATA_SOURCE: 'That broker cannot provide market data.',
  IBKR_ENGINE_OWNED: 'Interactive Brokers connects through TWS / IB Gateway — see IB Connection.',
}

export function formatMoney(v: number | null, currency = 'USD'): string {
  if (v === null || v === undefined || Number.isNaN(v)) return '—'
  const sym = currency === 'INR' ? '₹' : '$'
  return sym + Math.round(v).toLocaleString('en-US')
}
