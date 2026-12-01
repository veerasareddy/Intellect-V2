// PROTOTYPE ONLY. The mock backend accepts any username and password and hands back a test token, and
// this file keeps that token in localStorage for 12 hours so the screens can be reviewed. None of it
// is a security design. With the Rust engine the session is server-authoritative: the engine issues,
// expires and revokes it, secrets stay in the OS keychain (REQ-SEC-003), and going live is a
// separate, re-authenticated command that does not survive a restart (ADR-0015, docs/spec/21).
// The keys are V2's own (`intellect_v2_*`); V2 reads nothing V1 wrote.
import type { Environment } from './environment'

const KEYS = {
  token: 'intellect_v2_session_token',
  user: 'intellect_v2_session_user',
  environment: 'intellect_v2_session_env',
  expiry: 'intellect_v2_session_expiry',
  telegramSetup: 'intellect_v2_telegram_setup_needed',
} as const

export const SESSION_MS = 12 * 60 * 60 * 1000

export interface Session {
  readonly token: string
  readonly username: string
  readonly environment: Environment
  readonly telegramSetupNeeded: boolean
}

type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>

const browserStore = (): Store | null => {
  try {
    return window.localStorage
  } catch {
    return null
  }
}

export function clearSession(store: Store | null = browserStore()): void {
  if (!store) return
  for (const key of Object.values(KEYS)) store.removeItem(key)
}

export function saveSession(session: Session, now = Date.now(), store: Store | null = browserStore()): void {
  if (!store) return
  store.setItem(KEYS.token, session.token)
  store.setItem(KEYS.user, session.username)
  store.setItem(KEYS.environment, session.environment)
  store.setItem(KEYS.expiry, String(now + SESSION_MS))
  if (session.telegramSetupNeeded) store.setItem(KEYS.telegramSetup, '1')
  else store.removeItem(KEYS.telegramSetup)
}

/** The stored session, or null when there is none or it has expired (an expired one is erased). */
export function loadSession(now = Date.now(), store: Store | null = browserStore()): Session | null {
  if (!store) return null
  const token = store.getItem(KEYS.token)
  if (!token) return null
  const expiry = Number(store.getItem(KEYS.expiry))
  if (Number.isFinite(expiry) && expiry > 0 && now > expiry) {
    clearSession(store)
    return null
  }
  return {
    token,
    username: store.getItem(KEYS.user) ?? '',
    environment: store.getItem(KEYS.environment) === 'live' ? 'live' : 'paper',
    telegramSetupNeeded: store.getItem(KEYS.telegramSetup) === '1',
  }
}
