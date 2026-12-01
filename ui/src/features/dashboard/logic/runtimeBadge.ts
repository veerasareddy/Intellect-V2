// "Source: RUNTIME" and the live-sync indicator in the header: where the data comes from and whether it is syncing.
import type { HealthSnapshot } from '@/data/health'

type SyncTone = 'live' | 'off' | 'other'

interface RuntimeBadge {
  readonly label: 'RUNTIME' | 'DEGRADED' | 'UNKNOWN'
  readonly tone: 'live' | 'offline' | 'warn'
  readonly degradedReason: string | null
  readonly sync: { readonly prices: string; readonly options: string; readonly mode: string; readonly tone: SyncTone } | null
}

const age = (seconds: number | null | undefined): string => (seconds == null ? '—' : `${String(Math.round(seconds))}s`)

const SOURCES: Readonly<Record<string, Pick<RuntimeBadge, 'label' | 'tone'>>> = {
  runtime_store: { label: 'RUNTIME', tone: 'live' },
  degraded: { label: 'DEGRADED', tone: 'offline' },
}
const UNKNOWN: Pick<RuntimeBadge, 'label' | 'tone'> = { label: 'UNKNOWN', tone: 'warn' }
const SYNC_TONES: Readonly<Record<string, SyncTone>> = { continuous: 'live', none: 'off' }

const sourceOf = (snapshot: HealthSnapshot): string =>
  snapshot.source ?? snapshot.data_source ?? snapshot.runtime_info?.data_source ?? 'unknown'

function syncOf(info: HealthSnapshot['runtime_info']): NonNullable<RuntimeBadge['sync']> {
  const mode = info?.runtime_event_mode ?? 'none'
  const ages = info?.sync_ages ?? {}
  return { prices: age(ages.prices), options: age(ages.options), mode, tone: SYNC_TONES[mode] ?? 'other' }
}

export function runtimeBadge(snapshot: HealthSnapshot): RuntimeBadge {
  const kind = SOURCES[sourceOf(snapshot)] ?? UNKNOWN
  return {
    ...kind,
    degradedReason: kind.label === 'DEGRADED' ? (snapshot.degraded_reason ?? null) : null,
    sync: kind.label === 'RUNTIME' ? syncOf(snapshot.runtime_info) : null,
  }
}

export const syncText = (mode: string, tone: SyncTone): string =>
  tone === 'live' ? '● LIVE SYNC' : tone === 'off' ? '○ SYNC OFF' : `🔄 ${mode}`
