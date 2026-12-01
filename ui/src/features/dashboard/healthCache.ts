// The last good snapshot is kept for five minutes so the Dashboard shows data at once on reload,
// including during the 30–60 s a restart takes. It is validated like any other snapshot.
import { healthSnapshotSchema, type HealthSnapshot } from '@/data/health'

const KEY = 'intellect_v2_health_cache'
const CACHE_TTL_MS = 5 * 60 * 1000

export function loadCachedHealth(nowMs: number): HealthSnapshot | null {
  try {
    const raw = localStorage.getItem(KEY)
    if (!raw) return null
    const value = JSON.parse(raw) as { cachedAt?: unknown; snapshot?: unknown }
    if (typeof value.cachedAt !== 'number' || nowMs - value.cachedAt > CACHE_TTL_MS) return null
    const parsed = healthSnapshotSchema.safeParse(value.snapshot)
    return parsed.success ? parsed.data : null
  } catch {
    return null
  }
}

export function saveCachedHealth(snapshot: HealthSnapshot, nowMs: number): void {
  try {
    localStorage.setItem(KEY, JSON.stringify({ cachedAt: nowMs, snapshot }))
  } catch { /* storage full or unavailable: the cache is optional */ }
}
