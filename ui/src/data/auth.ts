import { z } from 'zod'
import { isEnvironment, type Environment } from './environment'
import { getJson, postJson, type ApiResult } from './http'
import type { Session } from './session'

const PROBE_TIMEOUT_MS = 4000

// ── Sign in ─────────────────────────────────────────────────────────────────
const loginReply = z.object({
  token: z.string().min(1),
  username: z.string(),
  display_name: z.string().optional(),
  telegram_setup_needed: z.boolean().optional(),
})

export interface Credentials {
  readonly username: string
  readonly password: string
  readonly environment: Environment
}

export async function signIn(credentials: Credentials): Promise<ApiResult<Session>> {
  const result = await postJson('/api/auth/login', credentials, loginReply)
  if (!result.ok) return result
  const { token, username, display_name, telegram_setup_needed } = result.data
  return {
    ok: true,
    data: {
      token,
      username: display_name ?? username,
      environment: credentials.environment,
      telegramSetupNeeded: telegram_setup_needed ?? false,
    },
  }
}

// ── Is the server up, and which broker environments are open? ───────────────
const metaReply = z.object({
  data: z.object({ active_environment: z.string().optional(), environment: z.string().optional() }),
})
const twsReply = z.object({ data: z.object({ paper: z.boolean().optional(), live: z.boolean().optional() }) })

export interface TwsPorts {
  readonly paper: boolean
  readonly live: boolean
}

/** What one probe of the server found. TWS is informational; only reachability gates sign-in. */
type ServerProbe =
  | { readonly reachable: false }
  | { readonly reachable: true; readonly activeEnvironment: Environment | null; readonly tws: TwsPorts | null }

export async function probeServer(): Promise<ServerProbe> {
  const [meta, tws] = await Promise.all([
    getJson('/api/config/meta', metaReply, { timeoutMs: PROBE_TIMEOUT_MS }),
    getJson('/api/auth/tws-status', twsReply, { timeoutMs: PROBE_TIMEOUT_MS }),
  ])
  if (!tws.ok && tws.failure.kind === 'network') return { reachable: false }
  const active = meta.ok ? (meta.data.data.active_environment ?? meta.data.data.environment) : undefined
  return {
    reachable: true,
    activeEnvironment: isEnvironment(active) ? active : null,
    tws: tws.ok ? { paper: tws.data.data.paper ?? false, live: tws.data.data.live ?? false } : null,
  }
}

// ── Version the backend reports ─────────────────────────────────────────────
const buildReply = z.object({
  data: z.object({
    version: z.string(),
    git_sha: z.string().optional(),
    boot_id: z.string().optional(),
    in_docker: z.boolean().optional(),
    seed_date: z.string().optional(),
  }),
})

export type BuildInfo = z.infer<typeof buildReply>['data']

export async function fetchBuildInfo(): Promise<BuildInfo | null> {
  const result = await getJson('/api/system/app-version', buildReply, { timeoutMs: PROBE_TIMEOUT_MS })
  return result.ok ? result.data.data : null
}

export async function fetchAppVersion(): Promise<string | null> {
  return (await fetchBuildInfo())?.version ?? null
}
